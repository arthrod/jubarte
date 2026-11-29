// SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC
//
// SPDX-License-Identifier: Apache-2.0

//! Runtime integration: admission precedes blocking work and outlives its caller.

use jubarte_mcp::confinement::{CancellationToken, JobGate};
use std::{
    future::Future,
    sync::{Arc, mpsc},
    task::{Context, Waker},
};

#[test]
fn mcp_confinement_aborted_request_does_not_release_running_worker() {
    tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap()
        .block_on(async {
            let gate = Arc::new(JobGate::default());
            let worker_gate = gate.clone();
            let (started_tx, started_rx) = tokio::sync::oneshot::channel();
            let (finish_tx, finish_rx) = mpsc::channel();
            let request = tokio::spawn(async move {
                let permit = worker_gate
                    .acquire(&CancellationToken::new())
                    .await
                    .unwrap();
                tokio::task::spawn_blocking(move || {
                    let _permit = permit;
                    started_tx.send(()).unwrap();
                    finish_rx.recv().unwrap();
                })
                .await
                .unwrap();
            });
            started_rx.await.unwrap();
            request.abort();
            assert!(request.await.unwrap_err().is_cancelled());
            let token = CancellationToken::new();
            let mut next = Box::pin(gate.acquire(&token));
            assert!(
                next.as_mut()
                    .poll(&mut Context::from_waker(Waker::noop()))
                    .is_pending()
            );
            finish_tx.send(()).unwrap();
            let permit = next.await.unwrap();
            drop(permit);
        });
}
