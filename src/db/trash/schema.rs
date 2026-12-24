//! What hangs on a document, read from the database itself: a table added later is kept in the
//! trash and restored without anyone having to remember it.

use std::collections::{HashMap, HashSet};

use anyhow::Result;
use sqlx::{FromRow, PgConnection};

/// How `pg_constraint.confdeltype` says that the row goes, or that its pointer is emptied.
const CASCADE: &str = "c";
const SET_NULL: &str = "n";

pub(super) const DOCUMENTS: &str = "documents";

#[derive(Debug, Clone, FromRow)]
pub(super) struct ForeignKey {
    pub table: String,
    pub columns: Vec<String>,
    pub target: String,
    pub target_columns: Vec<String>,
    on_delete: String,
}

impl ForeignKey {
    /// The condition that `row` (an alias of this table) points at `target` (an alias of the other).
    pub fn joins(&self, row: &str, target: &str) -> String {
        let pairs = self.columns.iter().zip(&self.target_columns);
        pairs
            .map(|(own, other)| format!("{row}.{} = {target}.{}", quoted(own), quoted(other)))
            .collect::<Vec<_>>()
            .join(" AND ")
    }

    fn goes_with_target(&self) -> bool {
        self.on_delete == CASCADE
    }

    pub fn is_emptied(&self) -> bool {
        self.on_delete == SET_NULL
    }
}

/// Rows that hang on a document: the table, and the keys that lead from it to `documents`.
#[derive(Debug, Clone)]
pub(super) struct Hanging {
    pub table: String,
    pub path: Vec<ForeignKey>,
}

pub(super) struct Schema {
    keys: Vec<ForeignKey>,
    /// The columns of each table that can be written, so not the generated ones.
    columns: HashMap<String, Vec<String>>,
    primary: HashMap<String, Vec<String>>,
}

pub(super) fn quoted(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

impl Schema {
    pub async fn load(conn: &mut PgConnection) -> Result<Self> {
        let keys = sqlx::query_as(
            "SELECT DISTINCT own.relname::text AS table, target.relname::text AS target,
                    c.confdeltype::text AS on_delete,
                    ARRAY(SELECT a.attname::text FROM unnest(c.conkey) WITH ORDINALITY k(n, i)
                          JOIN pg_attribute a ON a.attrelid = c.conrelid AND a.attnum = k.n
                          ORDER BY k.i) AS columns,
                    ARRAY(SELECT a.attname::text FROM unnest(c.confkey) WITH ORDINALITY k(n, i)
                          JOIN pg_attribute a ON a.attrelid = c.confrelid AND a.attnum = k.n
                          ORDER BY k.i) AS target_columns
             FROM pg_constraint c
             JOIN pg_class own ON own.oid = c.conrelid
             JOIN pg_class target ON target.oid = c.confrelid
             WHERE c.contype = 'f' AND own.relnamespace = (SELECT relnamespace FROM pg_class WHERE oid = 'documents'::regclass)
             ORDER BY 1, 4",
        )
        .fetch_all(&mut *conn)
        .await?;
        let columns: Vec<(String, Vec<String>, Vec<String>)> = sqlx::query_as(
            "SELECT t.relname::text,
                    array_agg(a.attname::text ORDER BY a.attnum) FILTER (WHERE a.attgenerated = ''),
                    COALESCE(array_agg(a.attname::text ORDER BY a.attnum)
                             FILTER (WHERE a.attnum = ANY(p.conkey)), '{}')
             FROM pg_class t
             JOIN pg_attribute a ON a.attrelid = t.oid AND a.attnum > 0 AND NOT a.attisdropped
             LEFT JOIN pg_constraint p ON p.conrelid = t.oid AND p.contype = 'p'
             WHERE t.relkind = 'r'
               AND t.relnamespace = (SELECT relnamespace FROM pg_class WHERE oid = 'documents'::regclass)
             GROUP BY t.oid, t.relname",
        )
        .fetch_all(&mut *conn)
        .await?;
        let mut schema = Self {
            keys,
            columns: HashMap::new(),
            primary: HashMap::new(),
        };
        for (table, writable, primary) in columns {
            schema.columns.insert(table.clone(), writable);
            schema.primary.insert(table, primary);
        }
        Ok(schema)
    }

    /// Rows that are deleted with a document. A table is followed on the shortest way only: one
    /// that belongs to a document and also to one of its photos is not listed twice.
    pub fn deleted_with_document(&self) -> Vec<Hanging> {
        let mut found: Vec<Hanging> = Vec::new();
        let mut seen: HashSet<&str> = HashSet::from([DOCUMENTS]);
        let mut level: Vec<Hanging> = vec![Hanging {
            table: DOCUMENTS.into(),
            path: Vec::new(),
        }];
        while !level.is_empty() {
            let next = self.pointing_at(&level, |key| {
                key.goes_with_target() && !seen.contains(key.table.as_str())
            });
            for key in &self.keys {
                if next.iter().any(|hanging| hanging.table == key.table) {
                    seen.insert(&key.table);
                }
            }
            found.extend(next.iter().cloned());
            level = next;
        }
        found
    }

    /// Rows that stay, but lose their pointer to the document or to a row deleted with it. The
    /// first key of the path is that pointer.
    pub fn pointing_at_document(&self) -> Vec<Hanging> {
        let mut level = self.deleted_with_document();
        level.push(Hanging {
            table: DOCUMENTS.into(),
            path: Vec::new(),
        });
        self.pointing_at(&level, |key| {
            key.is_emptied() && key.columns.len() == 1 && !self.primary_key(&key.table).is_empty()
        })
    }

    fn pointing_at(&self, level: &[Hanging], wanted: impl Fn(&ForeignKey) -> bool) -> Vec<Hanging> {
        let mut found = Vec::new();
        for target in level {
            for key in self.keys.iter().filter(|key| key.target == target.table) {
                if wanted(key) {
                    let mut path = vec![key.clone()];
                    path.extend(target.path.iter().cloned());
                    found.push(Hanging {
                        table: key.table.clone(),
                        path,
                    });
                }
            }
        }
        found
    }

    pub fn keys_of<'a>(&'a self, table: &'a str) -> impl Iterator<Item = &'a ForeignKey> {
        self.keys.iter().filter(move |key| key.table == table)
    }

    /// The columns of a table that can be written; none when there is no such table.
    pub fn columns(&self, table: &str) -> &[String] {
        self.columns.get(table).map_or(&[], Vec::as_slice)
    }

    pub fn primary_key(&self, table: &str) -> &[String] {
        self.primary.get(table).map_or(&[], Vec::as_slice)
    }
}
