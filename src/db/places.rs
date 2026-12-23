//! The addresses in people's and organisations' records, and where they are.

use std::collections::HashMap;

use anyhow::Result;
use sqlx::FromRow;
use uuid::Uuid;

use super::Database;
use crate::models::parties::PartyRef;
use crate::parties::catalogue::PartyKind;
use crate::places::{plain, Precision};

/// Facts that say where something is.
const PLACE_FIELDS: &str = "(f.field LIKE 'address.%' AND f.field <> 'address.geo'
     OR f.field IN ('birth.place', 'death.place', 'native_place', 'founding.place'))";

/// How long an address the geocoder did not know is left alone.
const ASK_AGAIN_DAYS: i32 = 90;

/// An address in a record.
#[derive(Debug, Clone)]
pub struct RecordedAddress {
    pub fact_id: Uuid,
    pub party: PartyRef,
    pub field: String,
    pub address: String,
    pub start: Option<String>,
    pub end: Option<String>,
}

/// Where an address was put.
#[derive(Debug, Clone, Copy, FromRow)]
pub struct KnownPosition {
    pub lat: Option<f64>,
    pub lon: Option<f64>,
    /// By hand, rather than by the geocoder.
    pub by_user: bool,
    /// Only the street is known, not the house.
    pub on_street: bool,
}

impl Database {
    /// Every address, place and pair of coordinates in the user's records.
    pub async fn recorded_addresses(
        &self,
        user_id: Uuid,
        kind: Option<PartyKind>,
        party_id: Option<Uuid>,
    ) -> Result<Vec<RecordedAddress>> {
        #[derive(FromRow)]
        struct Row {
            fact_id: Uuid,
            party_id: Uuid,
            party_kind: String,
            party_name: String,
            field: String,
            address: String,
            start_text: Option<String>,
            end_text: Option<String>,
        }
        let sql = format!(
            "SELECT f.id AS fact_id, r.id AS party_id, r.kind AS party_kind, r.name AS party_name, f.field,
                    CASE WHEN {PLACE_FIELDS} OR f.field = 'address.geo' THEN f.value ELSE f.place END AS address,
                    f.start_text, f.end_text
             FROM party_facts f JOIN parties p ON p.id = f.party_id
             JOIN parties r ON r.id = COALESCE(p.merged_into, p.id)
             WHERE f.user_id = $1 AND f.status = 'accepted' AND ($2::text IS NULL OR r.kind = $2)
               AND ($3::uuid IS NULL OR r.id = $3)
               AND CASE WHEN {PLACE_FIELDS} OR f.field = 'address.geo' THEN f.value ELSE COALESCE(f.place, '') END <> ''
             ORDER BY r.norm, r.id, f.field, f.created_at"
        );
        let rows: Vec<Row> = sqlx::query_as(sqlx::AssertSqlSafe(sql))
            .bind(user_id)
            .bind(kind.map(PartyKind::as_str))
            .bind(party_id)
            .fetch_all(&self.pool)
            .await?;
        Ok(rows
            .into_iter()
            .map(|r| RecordedAddress {
                fact_id: r.fact_id,
                party: PartyRef {
                    id: r.party_id,
                    kind: PartyKind::parse(&r.party_kind).unwrap_or(PartyKind::Person),
                    name: r.party_name,
                },
                field: r.field,
                address: r.address,
                start: r.start_text,
                end: r.end_text,
            })
            .collect())
    }

    /// Positions set by hand or found online, by plain address. One the geocoder did not know
    /// has none, and is left out once it may be asked about again.
    pub async fn known_positions(&self, user_id: Uuid) -> Result<HashMap<String, KnownPosition>> {
        #[derive(FromRow)]
        struct Row {
            norm: String,
            #[sqlx(flatten)]
            position: KnownPosition,
        }
        let rows: Vec<Row> = sqlx::query_as(
            "SELECT norm, lat, lon, origin = 'user' AS by_user,
                    precision = 'street' AS on_street
             FROM address_positions
             WHERE user_id = $1 AND (lat IS NOT NULL OR updated_at > NOW() - make_interval(days => $2))",
        )
        .bind(user_id)
        .bind(ASK_AGAIN_DAYS)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().map(|r| (r.norm, r.position)).collect())
    }

    /// Puts an address somewhere by hand; `None` takes that back.
    pub async fn pin_address(
        &self,
        user_id: Uuid,
        address: &str,
        position: Option<(f64, f64)>,
    ) -> Result<()> {
        let Some(position) = position else {
            sqlx::query("DELETE FROM address_positions WHERE user_id = $1 AND norm = $2")
                .bind(user_id)
                .bind(plain(address))
                .execute(&self.pool)
                .await?;
            return Ok(());
        };
        let (lat, lon) = position;
        let exact = Some((lat, lon, Precision::Exact));
        self.keep_position(user_id, address, exact, "user").await
    }

    /// Remembers what the geocoder said about an address.
    pub async fn keep_online_position(
        &self,
        user_id: Uuid,
        address: &str,
        position: Option<(f64, f64, Precision)>,
    ) -> Result<()> {
        self.keep_position(user_id, address, position, "online")
            .await
    }

    /// What was set by hand is only replaced by hand.
    async fn keep_position(
        &self,
        user_id: Uuid,
        address: &str,
        position: Option<(f64, f64, Precision)>,
        origin: &str,
    ) -> Result<()> {
        sqlx::query(
            "INSERT INTO address_positions AS a (user_id, norm, address, lat, lon, origin, precision)
             VALUES ($1, $2, $3, $4, $5, $6, $7)
             ON CONFLICT (user_id, norm) DO UPDATE
             SET lat = EXCLUDED.lat, lon = EXCLUDED.lon, origin = EXCLUDED.origin,
                 precision = EXCLUDED.precision, updated_at = NOW()
             WHERE a.origin <> 'user' OR EXCLUDED.origin = 'user'",
        )
        .bind(user_id)
        .bind(plain(address))
        .bind(address)
        .bind(position.map(|p| p.0))
        .bind(position.map(|p| p.1))
        .bind(origin)
        .bind(match position {
            Some((_, _, Precision::Street)) => "street",
            _ => "exact",
        })
        .execute(&self.pool)
        .await?;
        Ok(())
    }
}
