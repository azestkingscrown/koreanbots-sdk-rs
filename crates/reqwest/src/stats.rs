//! Tokio-based automatic Koreanbots bot statistics poster.
//!
//! Koreanbots rate limits `POST /v2/bots/{id}/stats` to **3 requests per 3 minutes** and requires
//! at least one call every 48 hours to keep a bot listed as online. [`StatsUpdaterConfig`] defaults
//! to a 10-minute interval (well under the route limit) while `max_unchanged_interval` forces a
//! periodic heartbeat even when the collected server count has not changed.
//!
//! Duplicate updates are skipped by default; the heartbeat guarantees the 48-hour online rule is
//! never violated.

use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

use koreanbots_core::model::BotStatsUpdate;
use tokio::sync::watch;
use tokio::task::JoinHandle;

use crate::KoreanbotsReqwestClient;

/// Default periodic update interval (10 minutes).
pub const DEFAULT_UPDATE_INTERVAL: Duration = Duration::from_secs(10 * 60);
/// Default forced heartbeat interval for unchanged statistics (24 hours).
pub const DEFAULT_MAX_UNCHANGED_INTERVAL: Duration = Duration::from_secs(24 * 60 * 60);

type ErrorHandler = Arc<dyn Fn(&str) + Send + Sync>;

/// Configuration for [`spawn_stats_updater`] / [`spawn_client_stats_updater`].
#[derive(Clone)]
pub struct StatsUpdaterConfig {
    /// How often the upstream statistics are collected and considered for posting.
    pub interval: Duration,
    /// Maximum time between posts even when the value has not changed (48-hour online rule).
    pub max_unchanged_interval: Duration,
    /// Delay before the first collection/update (default: immediate).
    pub initial_delay: Duration,
    on_error: Option<ErrorHandler>,
}

impl Default for StatsUpdaterConfig {
    fn default() -> Self {
        Self {
            interval: DEFAULT_UPDATE_INTERVAL,
            max_unchanged_interval: DEFAULT_MAX_UNCHANGED_INTERVAL,
            initial_delay: Duration::ZERO,
            on_error: None,
        }
    }
}

impl StatsUpdaterConfig {
    /// Creates a configuration with the recommended defaults.
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets how often statistics are collected.
    pub fn with_interval(mut self, interval: Duration) -> Self {
        self.interval = interval;
        self
    }

    /// Sets the maximum interval between posts when statistics are unchanged.
    pub fn with_max_unchanged_interval(mut self, max_unchanged_interval: Duration) -> Self {
        self.max_unchanged_interval = max_unchanged_interval;
        self
    }

    /// Sets a delay before the first update.
    pub fn with_initial_delay(mut self, initial_delay: Duration) -> Self {
        self.initial_delay = initial_delay;
        self
    }

    /// Registers a callback invoked with the formatted error when an update fails.
    pub fn with_error_handler<F>(mut self, handler: F) -> Self
    where
        F: Fn(&str) + Send + Sync + 'static,
    {
        self.on_error = Some(Arc::new(handler));
        self
    }

    fn report_error(&self, message: &str) {
        if let Some(handler) = &self.on_error {
            handler(message);
        }
    }
}

/// Handle returned by [`spawn_stats_updater`], supporting graceful shutdown.
#[derive(Debug)]
pub struct StatsUpdaterHandle {
    tx: watch::Sender<bool>,
    join: Option<JoinHandle<()>>,
}

impl StatsUpdaterHandle {
    /// Requests shutdown and waits for the background task to finish.
    pub async fn shutdown(mut self) {
        let _ = self.tx.send(true);
        if let Some(join) = self.join.take() {
            let _ = join.await;
        }
    }

    /// Aborts the background task without waiting.
    pub fn abort(mut self) {
        if let Some(join) = self.join.take() {
            join.abort();
        }
    }

    /// Returns `true` once the background task has stopped.
    pub fn is_finished(&self) -> bool {
        self.join.as_ref().is_none_or(JoinHandle::is_finished)
    }
}

impl Drop for StatsUpdaterHandle {
    fn drop(&mut self) {
        if let Some(join) = self.join.take() {
            join.abort();
        }
    }
}

fn normalize_interval(interval: Duration) -> Duration {
    if interval.is_zero() {
        Duration::from_millis(1)
    } else {
        interval
    }
}

fn should_send(
    config: &StatsUpdaterConfig,
    last_stats: Option<BotStatsUpdate>,
    last_sent_at: Option<tokio::time::Instant>,
    stats: BotStatsUpdate,
    now: tokio::time::Instant,
) -> bool {
    if last_stats != Some(stats) {
        return true;
    }
    match last_sent_at {
        Some(last) => now.duration_since(last) >= config.max_unchanged_interval,
        None => true,
    }
}

/// Spawns a Tokio background task that periodically posts bot statistics.
///
/// `collect` returns the current [`BotStatsUpdate`] (read from your Discord framework cache), and
/// `update` performs the actual HTTP call. Updates are skipped when the value is unchanged until
/// `max_unchanged_interval` elapses.
///
/// The returned [`StatsUpdaterHandle`] aborts the task on drop; call
/// [`StatsUpdaterHandle::shutdown`] for a graceful stop.
pub fn spawn_stats_updater<F, U, Fut>(
    config: StatsUpdaterConfig,
    collect: F,
    update: U,
) -> StatsUpdaterHandle
where
    F: Fn() -> BotStatsUpdate + Send + 'static,
    U: Fn(BotStatsUpdate) -> Fut + Send + 'static,
    Fut: Future<Output = Result<(), String>> + Send + 'static,
{
    let (tx, mut rx) = watch::channel(false);
    let interval = normalize_interval(config.interval);
    let task_config = config.clone();

    let join = tokio::spawn(async move {
        if !task_config.initial_delay.is_zero() {
            tokio::select! {
                _ = tokio::time::sleep(task_config.initial_delay) => {}
                _ = rx.changed() => return,
            }
        }

        let mut ticker = tokio::time::interval(interval);
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);

        let mut last_stats: Option<BotStatsUpdate> = None;
        let mut last_sent_at: Option<tokio::time::Instant> = None;

        loop {
            tokio::select! {
                _ = ticker.tick() => {
                    let stats = collect();
                    let now = tokio::time::Instant::now();
                    if should_send(&task_config, last_stats, last_sent_at, stats, now) {
                        match update(stats).await {
                            Ok(()) => {
                                last_stats = Some(stats);
                                last_sent_at = Some(tokio::time::Instant::now());
                            }
                            Err(err) => task_config.report_error(&err),
                        }
                    }
                }
                _ = rx.changed() => break,
            }
        }
    });

    StatsUpdaterHandle {
        tx,
        join: Some(join),
    }
}

/// Convenience wrapper over [`spawn_stats_updater`] for a [`KoreanbotsReqwestClient`].
///
/// The statistics are posted to `bot_id` using `client`; errors are routed to the configured
/// error handler (or ignored when none is set).
pub fn spawn_client_stats_updater<F>(
    client: KoreanbotsReqwestClient,
    bot_id: impl Into<koreanbots_core::id::ResourceId>,
    config: StatsUpdaterConfig,
    collect: F,
) -> StatsUpdaterHandle
where
    F: Fn() -> BotStatsUpdate + Send + 'static,
{
    let bot_id = bot_id.into();
    spawn_stats_updater(config, collect, move |stats| {
        let client = client.clone();
        let bot_id = bot_id.clone();
        async move {
            client
                .update_bot_stats(bot_id, &stats)
                .await
                .map(|_| ())
                .map_err(|err| err.to_string())
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    #[test]
    fn should_send_logic_covers_change_heartbeat_and_initial() {
        let config = StatsUpdaterConfig::new()
            .with_interval(Duration::from_secs(60))
            .with_max_unchanged_interval(Duration::from_secs(180));
        let now = tokio::time::Instant::now();
        let stats = BotStatsUpdate::servers(1);

        assert!(should_send(&config, None, None, stats, now));
        assert!(should_send(
            &config,
            Some(stats),
            Some(now),
            BotStatsUpdate::servers(2),
            now
        ));
        assert!(!should_send(&config, Some(stats), Some(now), stats, now));
        assert!(!should_send(
            &config,
            Some(stats),
            Some(now),
            stats,
            now + Duration::from_secs(179)
        ));
        assert!(should_send(
            &config,
            Some(stats),
            Some(now),
            stats,
            now + Duration::from_secs(180)
        ));
    }

    #[tokio::test(start_paused = true)]
    async fn periodic_updates_skip_duplicates_and_force_heartbeat() {
        let sent = Arc::new(Mutex::new(Vec::<BotStatsUpdate>::new()));
        let counter = Arc::new(std::sync::atomic::AtomicU64::new(1));

        let collect_counter = Arc::clone(&counter);
        let collect = move || {
            BotStatsUpdate::servers(collect_counter.load(std::sync::atomic::Ordering::SeqCst))
        };

        let sent_recorder = Arc::clone(&sent);
        let update = move |stats: BotStatsUpdate| {
            sent_recorder.lock().unwrap().push(stats);
            async { Ok::<(), String>(()) }
        };

        let config = StatsUpdaterConfig::new()
            .with_interval(Duration::from_secs(60))
            .with_max_unchanged_interval(Duration::from_secs(180));
        let handle = spawn_stats_updater(config, collect, update);

        tokio::task::yield_now().await;
        assert_eq!(sent.lock().unwrap().len(), 1);

        // Unchanged after one interval -> skipped.
        tokio::time::advance(Duration::from_secs(60)).await;
        tokio::task::yield_now().await;
        assert_eq!(sent.lock().unwrap().len(), 1);

        // Changed value -> sent.
        counter.store(2, std::sync::atomic::Ordering::SeqCst);
        tokio::time::advance(Duration::from_secs(60)).await;
        tokio::task::yield_now().await;
        assert_eq!(sent.lock().unwrap().len(), 2);

        // Unchanged for the max interval -> forced heartbeat.
        tokio::time::advance(Duration::from_secs(181)).await;
        tokio::task::yield_now().await;
        assert_eq!(sent.lock().unwrap().len(), 3);

        handle.shutdown().await;
        assert_eq!(sent.lock().unwrap().len(), 3);
    }

    #[tokio::test]
    async fn client_stats_updater_accepts_numeric_bot_ids() {
        let handle = spawn_client_stats_updater(
            crate::unauthenticated_reqwest_client(),
            653_534_001_742_741_552u64,
            StatsUpdaterConfig::new().with_initial_delay(Duration::from_secs(3_600)),
            || BotStatsUpdate::servers(1),
        );
        handle.shutdown().await;
    }

    #[tokio::test(start_paused = true)]
    async fn update_errors_are_reported_and_retried() {
        let attempts = Arc::new(Mutex::new(0u32));
        let errors = Arc::new(Mutex::new(Vec::<String>::new()));

        let attempts_recorder = Arc::clone(&attempts);
        let errors_recorder = Arc::clone(&errors);

        let config = StatsUpdaterConfig::new()
            .with_interval(Duration::from_secs(60))
            .with_max_unchanged_interval(Duration::from_secs(180))
            .with_error_handler(move |msg| {
                errors_recorder.lock().unwrap().push(msg.to_owned());
            });

        let handle = spawn_stats_updater(
            config,
            || BotStatsUpdate::servers(1),
            move |_stats| {
                let attempts = Arc::clone(&attempts_recorder);
                async move {
                    let mut guard = attempts.lock().unwrap();
                    *guard += 1;
                    Err::<(), String>("network down".to_owned())
                }
            },
        );

        tokio::task::yield_now().await;
        tokio::time::advance(Duration::from_secs(60)).await;
        tokio::task::yield_now().await;

        assert_eq!(*attempts.lock().unwrap(), 2);
        assert_eq!(errors.lock().unwrap().len(), 2);
        handle.shutdown().await;
    }
}
