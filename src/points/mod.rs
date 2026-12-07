use std::collections::HashMap;

use serde::{Deserialize, Serialize};

const INVITE_BONUS_POINTS: u32 = 5;
const DAILY_INVITE_BONUS_CAP: u8 = 3;
const INVITE_ACTIVE_DAYS_REQUIRED: u8 = 3;
const INVITE_AGE_REQUIRED_SECS: u64 = 3 * 24 * 60 * 60;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Role {
    NewMember,
    LongTimeMember,
    Admin,
    Owner,
}

impl Role {
    pub(crate) fn daily_cap(self) -> u32 {
        match self {
            Self::NewMember => 30,
            Self::LongTimeMember | Self::Admin => 100,
            Self::Owner => 200,
        }
    }

    fn daily_base(self) -> u32 {
        match self {
            Self::NewMember => 20,
            Self::LongTimeMember | Self::Admin => 70,
            Self::Owner => 150,
        }
    }

    pub(crate) fn daily_quota(self, points: u32) -> u32 {
        self.daily_cap()
            .min(self.daily_base().saturating_add(points / 5))
    }
}

#[derive(Clone, Default, Deserialize, Serialize)]
pub(crate) struct PointsState {
    #[serde(default)]
    users: HashMap<i64, UserState>,
    #[serde(default)]
    invite_links: HashMap<i64, String>,
    #[serde(default)]
    invitees: HashMap<i64, InviteRecord>,
}

#[derive(Clone, Default, Deserialize, Serialize)]
struct UserState {
    points: u32,
    usage_day: String,
    used_tokens: u32,
    invite_bonus_day: String,
    invite_bonus_count: u8,
}

#[derive(Clone, Deserialize, Serialize)]
struct InviteRecord {
    inviter_user_id: i64,
    joined_at_unix_secs: u64,
    active_days: u8,
    last_active_day: Option<String>,
    bonus_awarded: bool,
}

impl PointsState {
    pub(crate) fn remaining_tokens(&mut self, user_id: i64, role: Role, today: &str) -> u32 {
        let account = self.users.entry(user_id).or_default();
        if account.usage_day != today {
            account.usage_day = today.to_owned();
            account.used_tokens = 0;
        }
        role.daily_quota(account.points)
            .saturating_sub(account.used_tokens)
    }

    pub(crate) fn record_usage(&mut self, user_id: i64, today: &str, tokens: u32) {
        let account = self.users.entry(user_id).or_default();
        if account.usage_day != today {
            account.usage_day = today.to_owned();
            account.used_tokens = 0;
        }
        account.used_tokens = account.used_tokens.saturating_add(tokens);
    }

    pub(crate) fn invite_link(&self, user_id: i64) -> Option<&str> {
        self.invite_links.get(&user_id).map(String::as_str)
    }

    pub(crate) fn register_invite_link(&mut self, user_id: i64, link: String) {
        self.invite_links.insert(user_id, link);
    }

    pub(crate) fn register_join(
        &mut self,
        invite_link: &str,
        invited_user_id: i64,
        joined_at_unix_secs: u64,
    ) -> bool {
        let Some(inviter_user_id) = self
            .invite_links
            .iter()
            .find_map(|(user_id, link)| (link == invite_link).then_some(*user_id))
        else {
            return false;
        };
        if inviter_user_id == invited_user_id || self.invitees.contains_key(&invited_user_id) {
            return false;
        }
        self.invitees.insert(
            invited_user_id,
            InviteRecord {
                inviter_user_id,
                joined_at_unix_secs,
                active_days: 0,
                last_active_day: None,
                bonus_awarded: false,
            },
        );
        true
    }

    pub(crate) fn record_activity(
        &mut self,
        user_id: i64,
        today: &str,
        now_unix_secs: u64,
    ) -> bool {
        let Some(invite) = self.invitees.get_mut(&user_id) else {
            return false;
        };
        let mut changed = false;
        if invite.last_active_day.as_deref() != Some(today) {
            invite.active_days = invite.active_days.saturating_add(1);
            invite.last_active_day = Some(today.to_owned());
            changed = true;
        }
        if invite.bonus_awarded
            || invite.active_days < INVITE_ACTIVE_DAYS_REQUIRED
            || now_unix_secs.saturating_sub(invite.joined_at_unix_secs) < INVITE_AGE_REQUIRED_SECS
        {
            return changed;
        }

        let inviter = self.users.entry(invite.inviter_user_id).or_default();
        if inviter.invite_bonus_day != today {
            inviter.invite_bonus_day = today.to_owned();
            inviter.invite_bonus_count = 0;
        }
        if inviter.invite_bonus_count >= DAILY_INVITE_BONUS_CAP {
            return changed;
        }
        inviter.points = inviter.points.saturating_add(INVITE_BONUS_POINTS);
        inviter.invite_bonus_count = inviter.invite_bonus_count.saturating_add(1);
        invite.bonus_awarded = true;
        true
    }
}

pub(crate) fn estimate_tokens(text: &str) -> u32 {
    u32::try_from(text.chars().count().div_ceil(4)).unwrap_or(u32::MAX)
}

#[cfg(test)]
mod tests {
    use super::{PointsState, Role, estimate_tokens};

    #[test]
    fn role_quotas_apply_points_and_caps() {
        assert_eq!(Role::NewMember.daily_quota(0), 20);
        assert_eq!(Role::NewMember.daily_quota(200), 30);
        assert_eq!(Role::LongTimeMember.daily_quota(0), 70);
        assert_eq!(Role::Admin.daily_quota(1_000), 100);
        assert_eq!(Role::Owner.daily_quota(1_000), 200);
    }

    #[test]
    fn token_estimate_uses_text_length() {
        assert_eq!(estimate_tokens(""), 0);
        assert_eq!(estimate_tokens("hello"), 2);
        assert_eq!(estimate_tokens("a".repeat(40).as_str()), 10);
    }

    #[test]
    fn token_usage_reduces_the_daily_quota_and_resets_on_a_new_day() {
        let mut state = PointsState::default();
        assert_eq!(
            state.remaining_tokens(10, Role::NewMember, "2026-01-01"),
            20
        );
        state.record_usage(10, "2026-01-01", 12);
        assert_eq!(state.remaining_tokens(10, Role::NewMember, "2026-01-01"), 8);
        assert_eq!(
            state.remaining_tokens(10, Role::NewMember, "2026-01-02"),
            20
        );
    }

    #[test]
    fn invite_bonus_requires_three_active_days_and_has_daily_cap() {
        let mut state = PointsState::default();
        let invite = "https://t.me/+one";
        state.register_invite_link(10, invite.to_owned());
        assert!(state.register_join(invite, 20, 1_000));
        assert!(!state.record_activity(20, "2026-01-01", 1_000 + 86_400));
        assert!(!state.record_activity(20, "2026-01-02", 1_000 + 2 * 86_400));
        assert!(state.record_activity(20, "2026-01-03", 1_000 + 3 * 86_400));
        assert_eq!(
            state.remaining_tokens(10, Role::NewMember, "2026-01-03"),
            21
        );
        assert!(!state.register_join(invite, 20, 1_000));
    }

    #[test]
    fn invite_bonus_is_capped_at_three_per_inviter_per_day() {
        let mut state = PointsState::default();
        let invite = "https://t.me/+one";
        state.register_invite_link(10, invite.to_owned());
        for user_id in 20..24 {
            assert!(state.register_join(invite, user_id, 1_000));
            for (day, offset) in [
                ("2026-01-01", 86_400),
                ("2026-01-02", 2 * 86_400),
                ("2026-01-03", 3 * 86_400),
            ] {
                state.record_activity(user_id, day, 1_000 + offset);
            }
        }
        assert_eq!(state.users.get(&10).unwrap().points, 15);
        assert_eq!(state.users.get(&10).unwrap().invite_bonus_count, 3);
    }
}
