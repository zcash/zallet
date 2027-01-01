/// Spawns a new asynchronous task, returning a `JoinHandle` for it.
///
/// This is a wrapper for [`tokio::task::spawn`] that takes a task name.
#[cfg(not(tokio_unstable))]
#[macro_export]
macro_rules! spawn {
    ( $name:expr, $f:expr ) => {
        tokio::task::spawn($f)
    };
}

/// Spawns a new asynchronous task, returning a `JoinHandle` for it.
///
/// This is a wrapper for [`tokio::task::spawn`] that takes a task name.
#[cfg(tokio_unstable)]
#[macro_export]
macro_rules! spawn {
    ( $name:expr, $f:expr ) => {
        tokio::task::Builder::new()
            .name($name)
            .spawn($f)
            .expect("panic to match tokio::task::spawn")
    };
}

/// Runs the provided closure on a thread where blocking is acceptable.
///
/// This is a wrapper for [`tokio::task::spawn_blocking`] that takes a task name.
#[cfg(not(tokio_unstable))]
#[macro_export]
macro_rules! spawn_blocking {
    ( $name:expr, $f:expr ) => {
        tokio::task::spawn_blocking($f)
    };
}

/// Runs the provided closure on a thread where blocking is acceptable.
///
/// This is a wrapper for [`tokio::task::spawn_blocking`] that takes a task name.
#[cfg(tokio_unstable)]
#[macro_export]
macro_rules! spawn_blocking {
    ( $name:expr, $f:expr ) => {
        tokio::task::Builder::new()
            .name($name)
            .spawn_blocking($f)
            .expect("panic to match tokio::task::spawn_blocking")
    };
}

/// A task that is cancelled when this value is dropped.
///
/// A [`JoinHandle`](tokio::task::JoinHandle) does not do this: its task continues.
pub(crate) struct AbortOnDrop<T>(tokio::task::JoinHandle<T>);

impl<T: Send + 'static> AbortOnDrop<T> {
    /// Spawns `task`.
    pub(crate) fn spawn(task: impl Future<Output = T> + Send + 'static) -> Self {
        Self(crate::spawn!("Abort on drop", task))
    }

    /// Waits for the result of the task.
    pub(crate) async fn join(mut self) -> Result<T, tokio::task::JoinError> {
        (&mut self.0).await
    }
}

impl<T> Drop for AbortOnDrop<T> {
    fn drop(&mut self) {
        self.0.abort();
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::AbortOnDrop;

    #[tokio::test]
    async fn dropped_task_is_cancelled() {
        let alive = Arc::new(());
        let held = alive.clone();
        let task = AbortOnDrop::spawn(async move {
            std::future::pending::<()>().await;
            drop(held);
        });
        tokio::task::yield_now().await;
        assert_eq!(Arc::strong_count(&alive), 2);

        drop(task);
        // The runtime drops the cancelled task when it runs the next time.
        while Arc::strong_count(&alive) > 1 {
            tokio::task::yield_now().await;
        }
    }

    #[tokio::test]
    async fn finished_task_returns_its_result() {
        let result = AbortOnDrop::spawn(async { 7 }).join().await;
        assert_eq!(result.expect("the task finishes"), 7);
    }
}
