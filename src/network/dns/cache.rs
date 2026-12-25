use std::{
    collections::HashMap,
    net::IpAddr,
    time::{Duration, Instant},
};

use super::IpTable;

const MAX_RETRY_DELAY: Duration = Duration::from_secs(60);

#[derive(Default)]
pub(super) struct Cache {
    pub(super) names: IpTable,
    // Last failure and delay before the next attempt, per address.
    failures: HashMap<IpAddr, (Instant, Duration)>,
}

impl Cache {
    pub(super) fn record(&mut self, ip: IpAddr, name: Option<String>, now: Instant) {
        if let Some(name) = name {
            self.failures.remove(&ip);
            self.names.insert(ip, name);
        } else {
            let delay = self
                .failures
                .get(&ip)
                .map_or(Duration::from_secs(1), |(_, delay)| {
                    (*delay * 2).min(MAX_RETRY_DELAY)
                });
            self.failures.insert(ip, (now, delay));
        }
    }

    pub(super) fn filter_retries(&mut self, ips: &mut Vec<IpAddr>, now: Instant) {
        if self.failures.is_empty() {
            return;
        }

        // Allow a full retry interval at the cap before discarding stale failures.
        self.failures
            .retain(|_, (failed_at, _)| now.duration_since(*failed_at) < MAX_RETRY_DELAY * 2);
        ips.retain(|ip| {
            self.failures
                .get(ip)
                .is_none_or(|(failed_at, delay)| now.duration_since(*failed_at) >= *delay)
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retries_back_off_independently_and_stop_at_one_minute() {
        let mut cache = Cache::default();
        let ip = IpAddr::from([192, 0, 2, 1]);
        let other = IpAddr::from([192, 0, 2, 2]);
        let mut now = Instant::now();

        for seconds in [1, 2, 4, 8, 16, 32, 60, 60] {
            cache.record(ip, None, now);
            now += Duration::from_secs(seconds);

            let mut ips = vec![ip, other];
            cache.filter_retries(&mut ips, now - Duration::from_nanos(1));
            assert_eq!(ips, [other]);

            let mut ips = vec![ip];
            cache.filter_retries(&mut ips, now);
            assert_eq!(ips, [ip]);
        }
    }

    #[test]
    fn success_and_inactivity_clear_failures() {
        let mut cache = Cache::default();
        let ip = IpAddr::from([192, 0, 2, 1]);
        let now = Instant::now();

        cache.record(ip, None, now);
        cache.record(ip, Some(ip.to_string()), now + Duration::from_secs(1));
        assert_eq!(cache.names[&ip], ip.to_string());
        assert!(cache.failures.is_empty());

        let other = IpAddr::from([192, 0, 2, 2]);
        cache.record(other, None, now);
        cache.filter_retries(&mut vec![], now + MAX_RETRY_DELAY * 2);
        assert!(cache.failures.is_empty());
    }
}
