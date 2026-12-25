use std::collections::{HashMap, VecDeque};
use std::sync::Arc;
use tokio::sync::{watch, RwLock};

const MAX_CANCELLED_SCOPES: usize = 1024;

#[derive(Default)]
struct BoundedScopeMap {
    map: HashMap<String, ScopedCancellationToken>,
    order: VecDeque<String>,
}

impl BoundedScopeMap {
    fn get(&self, key: &str) -> Option<&ScopedCancellationToken> {
        self.map.get(key)
    }

    fn cancel_and_record(&mut self, key: &str) -> ScopedCancellationToken {
        if let Some(existing) = self.map.get(key) {
            existing.cancel();
            return existing.clone();
        }
        while self.map.len() >= MAX_CANCELLED_SCOPES {
            if let Some(oldest) = self.order.pop_front() {
                self.map.remove(&oldest);
            } else {
                break;
            }
        }
        let token = ScopedCancellationToken::new();
        token.cancel();
        self.map.insert(key.to_string(), token.clone());
        self.order.push_back(key.to_string());
        token
    }

    fn remove(&mut self, key: &str) {
        if self.map.remove(key).is_some() {
            self.order.retain(|k| k != key);
        }
    }
}

struct ExecutionEntry {
    token: ScopedCancellationToken,
    turn_id: Option<String>,
    task_id: Option<String>,
    session_id: Option<String>,
}

/// An asynchronous, lightweight cancellation token.
#[derive(Clone)]
pub struct ScopedCancellationToken {
    tx: Arc<watch::Sender<bool>>,
    rx: watch::Receiver<bool>,
}

impl Default for ScopedCancellationToken {
    fn default() -> Self {
        Self::new()
    }
}

impl ScopedCancellationToken {
    pub fn new() -> Self {
        let (tx, rx) = watch::channel(false);
        Self {
            tx: Arc::new(tx),
            rx,
        }
    }

    /// Triggers cancellation on this token and all observers.
    pub fn cancel(&self) {
        let _ = self.tx.send(true);
    }

    /// Checks if cancellation has already been requested.
    pub fn is_cancelled(&self) -> bool {
        *self.rx.borrow()
    }

    /// Asynchronously waits until cancellation has been requested.
    pub async fn cancelled(&self) {
        let mut rx = self.rx.clone();
        if *rx.borrow() {
            return;
        }
        while rx.changed().await.is_ok() {
            if *rx.borrow() {
                break;
            }
        }
    }
}

/// Authoritative host registry coordinating scoped cancellation across executions, turns, and tasks.
#[derive(Clone, Default)]
pub struct CancellationRegistry {
    executions: Arc<RwLock<HashMap<String, ExecutionEntry>>>,
    turns: Arc<RwLock<BoundedScopeMap>>,
    tasks: Arc<RwLock<BoundedScopeMap>>,
    sessions: Arc<RwLock<BoundedScopeMap>>,
}

impl CancellationRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    /// Creates and returns a linked cancellation token for a tool execution.
    /// The token is cancelled if:
    /// 1. The specific tool execution is cancelled.
    /// 2. Or the parent turn is cancelled.
    /// 3. Or the parent task is cancelled.
    /// 4. Or the parent session is cancelled.
    pub async fn register_execution(
        &self,
        execution_id: &str,
        turn_id: Option<&str>,
        task_id: Option<&str>,
        session_id: Option<&str>,
    ) -> ScopedCancellationToken {
        let exec_token = ScopedCancellationToken::new();

        // Check if any parent scope is already cancelled
        let mut parent_already_cancelled = false;
        if let Some(s_id) = session_id {
            let lock = self.sessions.read().await;
            if let Some(s_token) = lock.get(s_id) {
                if s_token.is_cancelled() {
                    parent_already_cancelled = true;
                }
            }
        }
        if !parent_already_cancelled {
            if let Some(t_id) = turn_id {
                let lock = self.turns.read().await;
                if let Some(t_token) = lock.get(t_id) {
                    if t_token.is_cancelled() {
                        parent_already_cancelled = true;
                    }
                }
            }
        }
        if !parent_already_cancelled {
            if let Some(tsk_id) = task_id {
                let lock = self.tasks.read().await;
                if let Some(tsk_token) = lock.get(tsk_id) {
                    if tsk_token.is_cancelled() {
                        parent_already_cancelled = true;
                    }
                }
            }
        }

        if parent_already_cancelled {
            exec_token.cancel();
        }

        // Store execution token along with parent scope metadata for cascading cancellation & ownership checks
        let mut lock = self.executions.write().await;
        lock.insert(
            execution_id.to_string(),
            ExecutionEntry {
                token: exec_token.clone(),
                turn_id: turn_id.map(|s| s.to_string()),
                task_id: task_id.map(|s| s.to_string()),
                session_id: session_id.map(|s| s.to_string()),
            },
        );

        exec_token
    }

    /// Cancels a specific tool execution without affecting other concurrent tools.
    pub async fn cancel_execution(&self, execution_id: &str) -> bool {
        let lock = self.executions.read().await;
        if let Some(entry) = lock.get(execution_id) {
            entry.token.cancel();
            true
        } else {
            false
        }
    }

    /// Cancels a conversation turn, cascading cancellation to all linked running tool executions.
    pub async fn cancel_turn(&self, turn_id: &str) -> bool {
        {
            let mut lock = self.turns.write().await;
            lock.cancel_and_record(turn_id);
        }
        let lock = self.executions.read().await;
        for entry in lock.values() {
            if entry.turn_id.as_deref() == Some(turn_id) {
                entry.token.cancel();
            }
        }
        true
    }

    /// Cancels a background task, cascading cancellation to all linked running tool executions.
    pub async fn cancel_task(&self, task_id: &str) -> bool {
        {
            let mut lock = self.tasks.write().await;
            lock.cancel_and_record(task_id);
        }
        let lock = self.executions.read().await;
        for entry in lock.values() {
            if entry.task_id.as_deref() == Some(task_id) {
                entry.token.cancel();
            }
        }
        true
    }

    /// Cancels a session, cascading cancellation to all linked running tool executions.
    pub async fn cancel_session(&self, session_id: &str) -> bool {
        {
            let mut lock = self.sessions.write().await;
            lock.cancel_and_record(session_id);
        }
        let lock = self.executions.read().await;
        for entry in lock.values() {
            if entry.session_id.as_deref() == Some(session_id) {
                entry.token.cancel();
            }
        }
        true
    }

    /// Returns `(session_id, turn_id, task_id)` for an active execution if registered.
    pub async fn execution_scope(
        &self,
        execution_id: &str,
    ) -> Option<(Option<String>, Option<String>, Option<String>)> {
        let lock = self.executions.read().await;
        lock.get(execution_id).map(|entry| {
            (
                entry.session_id.clone(),
                entry.turn_id.clone(),
                entry.task_id.clone(),
            )
        })
    }

    /// Cleans up completed execution token to prevent memory growth.
    pub async fn cleanup_execution(&self, execution_id: &str) {
        let mut lock = self.executions.write().await;
        lock.remove(execution_id);
    }

    /// Removes a finished turn cancellation record.
    pub async fn cleanup_turn(&self, turn_id: &str) {
        self.turns.write().await.remove(turn_id);
    }

    /// Removes a finished task cancellation record.
    pub async fn cleanup_task(&self, task_id: &str) {
        self.tasks.write().await.remove(task_id);
    }

    /// Removes a finished session cancellation record.
    pub async fn cleanup_session(&self, session_id: &str) {
        self.sessions.write().await.remove(session_id);
    }

    /// Returns the number of currently active in-flight executions.
    pub async fn active_execution_count(&self) -> usize {
        let lock = self.executions.read().await;
        lock.len()
    }

    /// Lists the IDs of all currently registered in-flight tool executions.
    pub async fn list_active_executions(&self) -> Vec<String> {
        let lock = self.executions.read().await;
        lock.keys().cloned().collect()
    }

    /// Checks if a specific tool execution is currently registered as in-flight.
    pub async fn is_execution_active(&self, execution_id: &str) -> bool {
        let lock = self.executions.read().await;
        lock.contains_key(execution_id)
    }
}
