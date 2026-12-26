//! REPLAY ONLY, never landed. The worker half of `Database::query` on the calling
//! thread, so that thread counters see all of it. Every step from the admission of
//! the request to the worker's answer is the one `query_inner` takes; the quorum
//! barrier, authorization, the history lookup of archived rows and the hand-over to a blocking
//! thread are left to the complete `Database::query` runs.
use super::*;

impl Database {
    /// The current generation, or the same rows as readers see them while no
    /// structured directory is current.
    pub fn replay_generation(&self, stored: bool) -> Result<Arc<crate::Generation>> {
        let generation = self.engine.generation()?;
        Ok(if stored {
            generation
        } else {
            Arc::new(generation.replay_resident())
        })
    }

    pub fn replay_worker(
        &self,
        generation: &Arc<crate::Generation>,
        request: QueryRequest,
    ) -> Result<QueryResponse> {
        let deadline = std::time::Instant::now() + kasumi_store::NATIVE_READ_TIMEOUT;
        let cancellation = QueryCancellation::default();
        let waiting = query_admission::WaitingQuery::admit(
            self.admission(),
            &self.work,
            request,
            &cancellation,
        )?;
        let permit = self
            .query_slots
            .clone()
            .try_acquire_owned()
            .map_err(|_| Error::new(ErrorCode::Sealed, "replay needs a free query slot"))?;
        let limits = &generation.state.limits;
        let workspace = query_workspace(limits, &waiting.request)?;
        let (mut input, registration) =
            waiting.into_input(self.admission(), workspace, &cancellation)?;
        input
            .memory
            .reserve(query_input_workspace(&input.request, 3)?)?;
        std::hint::black_box(query_digest(&input.request)?);
        let work = QueryWork {
            generation: generation.clone(),
            request: input.request,
            cancellation,
            deadline,
            _permit: permit,
            memory: input.memory,
            registration,
        };
        work.run().response.map(|(response, _)| response)
    }

    /// Whether the persisted postings answer an equality on this field, so that
    /// the candidates of such a query come from storage.
    pub fn replay_reads_postings(
        &self,
        generation: &Arc<crate::Generation>,
        collection: &str,
        value: &serde_json::Value,
    ) -> Result<(bool, usize)> {
        use kasumi_query::DocumentSource;
        let deadline = std::time::Instant::now() + kasumi_store::NATIVE_READ_TIMEOUT;
        with_document_reads(generation, deadline, |reads| {
            let source = reads.source(collection)?;
            let mut ids = 0;
            let read = source
                .visit_field_posting(
                    0,
                    kasumi_query::FieldPredicate::Equals {
                        value,
                        kind: ScalarType::String,
                    },
                    &QueryCancellation::default(),
                    |_| {
                        ids += 1;
                        Ok(())
                    },
                )
                .map_err(source_read_error)?;
            Ok((read, ids))
        })
    }
}
