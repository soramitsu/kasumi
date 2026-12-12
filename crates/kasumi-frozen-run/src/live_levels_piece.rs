//! Stream each piece's rows straight into its frozen run. Only the optional
//! deletion run needs a side buffer, as it follows the data run on disk.
use super::{BulkFilter, Leaf, Link, index};
use crate::{BlockCodec, MAX_KEY, MAX_VALUE, write::RunWriter};
use std::{
    fs::File,
    io::{self, Seek, Write},
};

struct Piece {
    at: u64,
    first: Vec<u8>,
    charge: usize,
    deleted: Option<(RunWriter, Vec<u8>)>,
}

pub(super) struct PieceWriter<'a> {
    file: &'a mut File,
    target: usize,
    codec: BlockCodec,
    index: index::Builder,
    current: Option<Piece>,
    rows: RunWriter,
}

impl<'a> PieceWriter<'a> {
    pub(super) fn new(file: &'a mut File, target: usize, codec: BlockCodec) -> Self {
        Self {
            file,
            target,
            codec,
            index: index::Builder::default(),
            current: None,
            rows: RunWriter::live(codec),
        }
    }

    pub(super) fn push(&mut self, key: &[u8], value: Option<&[u8]>) -> io::Result<()> {
        if key.len() > MAX_KEY || value.is_some_and(|v| v.len() > MAX_VALUE) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "row exceeds live storage limits",
            ));
        }
        // Preserve the original piece boundaries, including one oversized
        // row alone. The run writer checks ordering inside each piece.
        let charge = 64 + key.len() + value.map_or(0, <[u8]>::len);
        if let Some(piece) = &self.current
            && piece.charge + charge > self.target
        {
            if key <= self.rows.last_key() {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "bulk keys must strictly increase",
                ));
            }
            self.flush()?;
        }
        let piece = match &mut self.current {
            Some(piece) => piece,
            None => self.current.insert(Piece {
                at: self.file.stream_position()?,
                first: key.to_vec(),
                charge: 0,
                deleted: None,
            }),
        };
        self.rows.push(self.file, key, value.unwrap_or_default())?;
        if value.is_none() {
            let (deletes, bytes) = piece
                .deleted
                .get_or_insert_with(|| (RunWriter::new(self.codec), Vec::new()));
            deletes.push(bytes, key, &[])?;
        }
        piece.charge += charge;
        Ok(())
    }

    fn flush(&mut self) -> io::Result<()> {
        let Some(piece) = self.current.take() else {
            return Ok(());
        };
        let last = self.rows.last_key().to_vec();
        let root = self.rows.finish(self.file)?;
        let end = self.file.stream_position()?;
        let rows = Link {
            at: piece.at,
            len: end - piece.at,
            root,
        };
        let deleted = if let Some((mut deletes, mut bytes)) = piece.deleted {
            let root = deletes.finish(&mut bytes)?;
            self.file.write_all(&bytes)?;
            Some(Link {
                at: end,
                len: bytes.len() as u64,
                root,
            })
        } else {
            None
        };
        self.index.push(
            self.file,
            Leaf {
                first: piece.first,
                last,
                rows,
                deleted,
            },
        )
    }

    pub(super) fn finish(mut self, filter: Option<&BulkFilter>) -> io::Result<[u8; 32]> {
        self.flush()?;
        self.index.finish(self.file, filter)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_out_of_order_key_before_starting_another_piece() {
        for key in [b"a", b"b"] {
            let mut file = tempfile::tempfile().unwrap();
            let mut pieces = PieceWriter::new(&mut file, 65, BlockCodec::Lz4);
            pieces.push(b"b", None).unwrap();
            assert_eq!(
                pieces.push(key, Some(&[])).unwrap_err().kind(),
                io::ErrorKind::InvalidInput
            );
            assert_eq!(file.metadata().unwrap().len(), 0);
        }
    }

    #[test]
    fn multiblock_tombstones_follow_the_complete_data_run() {
        // Every value in the data run is empty. Only every other key also
        // occurs in the deletion run. Both runs cross block boundaries.
        let keys: Vec<_> = (0..1024u16).map(|i| i.to_be_bytes().repeat(40)).collect();
        for codec in [BlockCodec::Lz4, BlockCodec::Zstd] {
            let mut file = tempfile::tempfile().unwrap();
            let mut pieces = PieceWriter::new(&mut file, super::super::PIECE_TARGET, codec);
            for (i, key) in keys.iter().enumerate() {
                pieces.push(key, (i % 2 != 0).then_some(&[][..])).unwrap();
            }
            let root = pieces.finish(None).unwrap();
            let link = index::open(&file, root).unwrap().unwrap();
            let index::Node::Leaf(leaf) = index::read(&file, link).unwrap() else {
                panic!("expected a single piece")
            };
            let deleted = leaf.deleted.unwrap();
            assert_eq!(leaf.rows.at, 0);
            assert_eq!(deleted.at, leaf.rows.len);
            assert_eq!(deleted.at + deleted.len, link.at);
            for (run, stride) in [(leaf.rows, 1), (deleted, 2)] {
                let dir = tempfile::tempdir().unwrap();
                let path = dir.path().join("run");
                let rows = keys.iter().step_by(stride).map(|key| (key, []));
                assert_eq!(
                    run.root,
                    crate::seal_with_codec(&path, rows, codec).unwrap()
                );
                let mut actual = vec![0; run.len as usize];
                crate::read_exact_at(&file, &mut actual, run.at).unwrap();
                assert_eq!(actual, std::fs::read(path).unwrap());
            }
        }
    }
}
