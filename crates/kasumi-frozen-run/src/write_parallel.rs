//! Compress independent live blocks concurrently. The writer alone touches
//! the output file. Cycling through the workers in submission order keeps
//! both the payload and the authenticated directory byte-for-byte ordered.
use super::*;
use std::{
    mem,
    sync::mpsc::{self, Receiver, SyncSender},
    thread::{self, JoinHandle},
};

const WORKERS: usize = 2;
const DEPTH: usize = 2;
const IN_FLIGHT: usize = WORKERS * DEPTH;

#[derive(Default)]
struct Block {
    raw: Vec<u8>,
    first: Vec<u8>,
    last: Vec<u8>,
    payload: Vec<u8>,
    entry: Vec<u8>,
}

struct Worker {
    input: Option<SyncSender<Block>>,
    output: Receiver<io::Result<Block>>,
    thread: Option<JoinHandle<()>>,
}

impl Worker {
    fn start(codec: BlockCodec) -> io::Result<Self> {
        let (input, jobs) = mpsc::sync_channel::<Block>(DEPTH);
        let (results, output) = mpsc::sync_channel(DEPTH);
        let thread = thread::Builder::new()
            .name("kasumi-compress".into())
            .spawn(move || {
                let mut encoder = BlockEncoder::default();
                for mut block in jobs {
                    block.payload.clear();
                    block.entry.clear();
                    let result = encoder
                        .encode(&block.raw, block.first != block.last, codec)
                        .and_then(|encoded| {
                            emit_block(
                                &mut block.payload,
                                &mut block.entry,
                                block.raw.len(),
                                &block.first,
                                &block.last,
                                encoded,
                            )
                        });
                    if results.send(result.map(|()| block)).is_err() {
                        break;
                    }
                }
            })?;
        Ok(Self {
            input: Some(input),
            output,
            thread: Some(thread),
        })
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        // Even on early return each worker has at most DEPTH outstanding
        // jobs. All remaining replies fit without another receive.
        drop(self.input.take());
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

pub(super) struct Queue {
    workers: [Worker; WORKERS],
    front: usize,
    pending: usize,
}

impl Queue {
    pub(super) fn start(codec: BlockCodec) -> Option<Box<Self>> {
        if thread::available_parallelism().ok()?.get() <= WORKERS {
            return None;
        }
        Self::new(codec).ok()
    }

    fn new(codec: BlockCodec) -> io::Result<Box<Self>> {
        Ok(Box::new(Self {
            workers: [Worker::start(codec)?, Worker::start(codec)?],
            front: 0,
            pending: 0,
        }))
    }

    fn receive(
        &mut self,
        file: &mut impl Write,
        directory: &mut Vec<u8>,
        blocks: &mut u32,
    ) -> io::Result<Block> {
        let block = self.workers[self.front]
            .output
            .recv()
            .map_err(|_| io::Error::other("block encoder stopped"))??;
        self.pending -= 1;
        self.front = (self.front + 1) % WORKERS;
        file.write_all(&block.payload)?;
        directory.extend_from_slice(&block.entry);
        *blocks += 1;
        Ok(block)
    }

    pub(super) fn drain(
        &mut self,
        file: &mut impl Write,
        directory: &mut Vec<u8>,
        blocks: &mut u32,
    ) -> io::Result<()> {
        while self.pending != 0 {
            self.receive(file, directory, blocks)?;
        }
        Ok(())
    }

    pub(super) fn fits(&self, directory: &[u8], blocks: u32) -> bool {
        // Leave room for both complete boundary keys and the optional
        // prefix length for every pending entry. Near either limit drain
        // first, then use the serial encoder's exact checks and tie rules.
        blocks as usize + self.pending < MAX_BLOCKS
            && directory.len() + (self.pending + 1) * (DIRECTORY_ENTRY_HEADER + 2 * MAX_KEY + 4)
                <= MAX_DIRECTORY
    }

    pub(super) fn submit(
        &mut self,
        file: &mut impl Write,
        directory: &mut Vec<u8>,
        blocks: &mut u32,
        raw: &mut Vec<u8>,
        first: &mut Vec<u8>,
        last: &mut Vec<u8>,
    ) -> io::Result<()> {
        let mut block = if self.pending == IN_FLIGHT {
            self.receive(file, directory, blocks)?
        } else {
            Block {
                raw: Vec::with_capacity(BLOCK_TARGET),
                ..Block::default()
            }
        };
        mem::swap(&mut block.raw, raw);
        mem::swap(&mut block.first, first);
        mem::swap(&mut block.last, last);
        let worker = &self.workers[(self.front + self.pending) % WORKERS];
        worker
            .input
            .as_ref()
            .unwrap()
            .send(block)
            .map_err(|_| io::Error::other("block encoder stopped"))?;
        self.pending += 1;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parallel_writer(codec: BlockCodec) -> RunWriter {
        let mut writer = RunWriter::new(codec);
        // Exercise the queue even on a single-core test host.
        writer.queue = Some(Queue::new(codec).unwrap());
        writer
    }

    #[test]
    fn parallel_and_serial_runs_match_across_oversized_rows_and_piece_boundaries() {
        for codec in [BlockCodec::Lz4, BlockCodec::Zstd] {
            let mut parallel = parallel_writer(codec);
            for count in [127, 1, 0, 37] {
                let mut serial = RunWriter::new(codec);
                let (mut actual, mut expected) = (Vec::new(), Vec::new());
                for n in 0..count {
                    let key = format!("history/{n:06}");
                    let len = if n == 43 { 3 * BLOCK_TARGET } else { 7101 + n };
                    let value = vec![n as u8; len];
                    serial.push(&mut expected, key.as_bytes(), &value).unwrap();
                    parallel.push(&mut actual, key.as_bytes(), &value).unwrap();
                    assert!(parallel.queue.as_ref().unwrap().pending <= IN_FLIGHT);
                }
                let root = serial.finish(&mut expected).unwrap();
                assert_eq!(parallel.finish(&mut actual).unwrap(), root);
                assert_eq!(actual, expected);
                assert_eq!(parallel.queue.as_ref().unwrap().pending, 0);
            }
        }
    }

    #[test]
    #[cfg(unix)]
    fn live_writer_releases_an_oversized_allocation_before_starting_workers() {
        let mut writer = RunWriter::live(BlockCodec::Lz4);
        let mut output = Vec::new();
        writer
            .push(&mut output, b"", &vec![5; BLOCK_TARGET * 3])
            .unwrap();
        for n in 0..12 {
            writer
                .push(&mut output, &[n], &[7; BLOCK_TARGET / 2])
                .unwrap();
            assert!(writer.raw.capacity() <= BLOCK_TARGET);
        }
        writer.finish(&mut output).unwrap();
    }

    #[test]
    fn full_queue_can_be_dropped_after_output_failure() {
        let mut writer = parallel_writer(BlockCodec::Lz4);
        let mut sink = &mut [][..];
        for n in 0..=IN_FLIGHT {
            writer
                .push(&mut sink, &[n as u8], &[7; BLOCK_TARGET / 2])
                .unwrap();
        }
        assert_eq!(writer.queue.as_ref().unwrap().pending, IN_FLIGHT);
        let error = writer.finish(&mut sink).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::WriteZero);
        drop(writer);
    }

    #[test]
    fn pending_blocks_are_counted_before_accepting_another_entry() {
        let mut writer = parallel_writer(BlockCodec::Lz4);
        writer
            .push(&mut io::sink(), b"a", &[1; BLOCK_TARGET / 2])
            .unwrap();
        writer
            .push(&mut io::sink(), b"b", &[2; BLOCK_TARGET / 2])
            .unwrap();
        let queue = writer.queue.as_ref().unwrap();
        assert_eq!(queue.pending, 1);
        assert!(queue.fits(&[], MAX_BLOCKS as u32 - 2));
        assert!(!queue.fits(&[], MAX_BLOCKS as u32 - 1));
    }
}
