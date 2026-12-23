//! Tells users about birthdays, death anniversaries and papers about to run out.

use std::time::Duration;

use chrono::Local;
use tracing::error;

use super::catalogue::{self, PartyKind};
use super::life;
use crate::db::Database;
use crate::models::parties::{DateKind, UpcomingDate};
use crate::models::CreateNotification;

/// Each day is looked at several times, in case the server was off; a reminder is sent once.
const EVERY: Duration = Duration::from_secs(6 * 60 * 60);
/// How many days before to remind: long enough to renew a paper or prepare a memorial.
const LONGEST_NOTICE: u32 = 30;

fn notice_days(kind: DateKind) -> i64 {
    match kind {
        DateKind::Expiry => LONGEST_NOTICE.into(),
        DateKind::Memorial => 7,
        DateKind::Birthday | DateKind::Anniversary => 3,
    }
}

pub async fn run(db: Database) {
    loop {
        if let Err(e) = send_due(&db).await {
            error!("Reminders not sent: {e:#}");
        }
        tokio::time::sleep(EVERY).await;
    }
}

/// Sends the reminders now due that were not sent yet; returns how many.
pub async fn send_due(db: &Database) -> anyhow::Result<usize> {
    let today = Local::now().date_naive();
    let mut sent = 0;
    for user_id in db.users_with_parties().await? {
        let facts = db.all_party_facts(user_id).await?;
        for due in life::upcoming(&facts, today, LONGEST_NOTICE) {
            let in_days = (due.date - today).num_days();
            if in_days <= notice_days(due.kind)
                && db.claim_party_reminder(due.fact_id, due.date).await?
            {
                db.create_notification(user_id, &notification(&due)).await?;
                sent += 1;
            }
        }
    }
    Ok(sent)
}

fn notification(due: &UpcomingDate) -> CreateNotification {
    let name = &due.party.name;
    let field = catalogue::field(due.party.kind, &due.field);
    let what = field.map_or(due.field.as_str(), |f| f.vi.as_str());
    let day = due.date.format("%d/%m/%Y");
    let title = match due.kind {
        DateKind::Birthday => format!("Sinh nhật {name}"),
        DateKind::Memorial => format!("Giỗ {name}"),
        DateKind::Anniversary => format!("Kỷ niệm: {what} – {name}"),
        DateKind::Expiry => format!("Sắp hết hạn: {what} – {name}"),
    };
    let years = due.years;
    let message = match (due.kind, &due.lunar) {
        (DateKind::Memorial, Some(lunar)) => {
            let which = years.map_or(String::new(), |n| format!(", giỗ lần thứ {n}"));
            format!("{day} (ngày {lunar} âm lịch){which}")
        }
        (DateKind::Birthday, _) => match years {
            Some(n) => format!("{day}, tròn {n} tuổi"),
            None => day.to_string(),
        },
        (DateKind::Anniversary, _) => match years {
            Some(n) => format!("{day}, {n} năm"),
            None => day.to_string(),
        },
        _ => day.to_string(),
    };
    let page = match due.party.kind {
        PartyKind::Person => "people",
        PartyKind::Organization => "organizations",
    };
    CreateNotification {
        notification_type: "info".into(),
        title,
        message,
        action_url: Some(format!("/{page}?party={}", due.party.id)),
        metadata: serde_json::to_value(due).ok(),
    }
}
