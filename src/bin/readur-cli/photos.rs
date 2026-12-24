//! `readur-cli photo` and `readur-cli map`.

use std::path::PathBuf;

use anyhow::Result;
use clap::{Args, Subcommand};
use reqwest::Method;
use serde_json::{json, Map, Value};

use super::Api;

#[derive(Subcommand)]
pub enum PhotoCommand {
    /// Photos, newest first
    List {
        #[command(flatten)]
        filter: Filter,
        #[arg(long, default_value_t = 50)]
        limit: u32,
        /// "next" of the page before
        #[arg(long)]
        cursor: Option<String>,
    },
    /// How many photos each month has
    Months {
        #[command(flatten)]
        filter: Filter,
    },
    /// Groups with photos in them; "list --group ID" shows one
    Albums,
    /// How many photos there are, and how far reading them has got
    Status,
    /// What is known about one photo
    Show {
        id: String,
    },
    /// Save a photo upright, as JPEG ("download" saves the original)
    Image {
        id: String,
        /// thumb or large
        #[arg(long, default_value = "large")]
        size: String,
        /// File to write, "-" for standard output
        #[arg(short, long)]
        output: PathBuf,
    },
    /// Change when or where photos were taken, or mark favourites
    Set {
        #[arg(required = true)]
        ids: Vec<String>,
        #[command(flatten)]
        change: Change,
    },
    /// The people in the photos
    People {
        /// Only those without a name
        #[arg(long)]
        unnamed: bool,
        /// The hidden ones
        #[arg(long)]
        hidden: bool,
        #[arg(long, default_value_t = 100)]
        limit: u32,
        #[arg(long, default_value_t = 0)]
        offset: u32,
    },
    /// Every face of a person, by group ID
    Faces {
        group_id: String,
    },
    /// Say who a group of faces is
    Name {
        group_id: String,
        /// Their name: finds the record of that name, or makes one
        #[arg(required_unless_present = "party")]
        name: Option<String>,
        /// Their record instead
        #[arg(long, conflicts_with = "name")]
        party: Option<String>,
    },
    /// Take the name of a group back
    Unname {
        group_id: String,
    },
    /// Do not show a passer-by; "show-person" undoes it
    HidePerson {
        group_id: String,
    },
    ShowPerson {
        group_id: String,
    },
    /// Groups that may be the same person
    Questions,
    /// OTHER is the same person as GROUP
    Same {
        group_id: String,
        other_id: String,
    },
    /// OTHER is not the same person as GROUP
    Different {
        group_id: String,
        other_id: String,
    },
    /// Move faces to the right person; without a destination, to somebody unknown
    Move {
        #[arg(required = true)]
        face_ids: Vec<String>,
        #[arg(long)]
        group: Option<String>,
        #[arg(long, conflicts_with = "group")]
        party: Option<String>,
        #[arg(long, conflicts_with_all = ["group", "party"])]
        name: Option<String>,
    },
    /// Turn looking for faces on or off
    Recognize {
        /// on or off
        #[arg(value_parser = on_off)]
        state: Switch,
    },
    /// Delete everything read from faces, and stop looking for them
    ForgetFaces,
}

#[derive(Subcommand)]
pub enum MapCommand {
    /// The addresses of people and organisations
    Places {
        /// person or organization
        #[arg(long)]
        kind: Option<String>,
        /// Only this record's
        #[arg(long)]
        party: Option<String>,
    },
    /// Photos with a position, close ones together
    Photos {
        /// 0 (the world) to 19 (a street)
        #[arg(long, default_value_t = 10)]
        zoom: u8,
        #[command(flatten)]
        filter: Filter,
    },
    /// Find a place, an address or coordinates
    Search {
        query: String,
        /// Also ask the online geocoder, when the server has one
        #[arg(long)]
        online: bool,
    },
    /// Put an address exactly where it is
    Pin {
        address: String,
        /// latitude,longitude; without it, the pin is taken away
        #[arg(long, value_parser = position, allow_hyphen_values = true)]
        at: Option<Value>,
    },
}

#[derive(Args)]
pub struct Filter {
    /// Words of the name, place, album, label, camera or people
    query: Option<String>,
    /// First day, e.g. 2024-05-15
    #[arg(long)]
    from: Option<String>,
    /// Last day
    #[arg(long)]
    to: Option<String>,
    /// Record ID of a person in them
    #[arg(long)]
    party: Option<String>,
    /// Face group ID of a person in them
    #[arg(long)]
    face_group: Option<String>,
    /// Group ID of the album
    #[arg(long)]
    group: Option<String>,
    #[arg(long)]
    favorite: bool,
    /// West,south,east,north in degrees
    #[arg(long, allow_hyphen_values = true)]
    bounds: Option<String>,
    /// Pictures of papers instead
    #[arg(long)]
    papers: bool,
}

impl Filter {
    /// The members that were given, as query parameters.
    fn query(self) -> Vec<(&'static str, String)> {
        let flag = |on: bool| on.then(|| "true".to_string());
        let members = [
            ("query", self.query),
            ("from", self.from),
            ("to", self.to),
            ("party_id", self.party),
            ("face_group_id", self.face_group),
            ("album_id", self.group),
            ("favorite", flag(self.favorite)),
            ("bounds", self.bounds),
            ("papers", flag(self.papers)),
        ];
        let given = members.into_iter();
        given
            .filter_map(|(key, value)| Some((key, value?)))
            .collect()
    }
}

#[derive(Args)]
#[group(required = true, multiple = true)]
pub struct Change {
    /// true or false
    #[arg(long)]
    favorite: Option<bool>,
    /// Local time, e.g. 1998-02-03T08:00:00
    #[arg(long)]
    taken_at: Option<String>,
    /// Minutes to move the time by, for a camera whose clock was wrong
    #[arg(long, allow_hyphen_values = true)]
    shift: Option<i32>,
    /// latitude,longitude
    #[arg(long, value_parser = position, allow_hyphen_values = true)]
    at: Option<Value>,
    /// Take the position away
    #[arg(long, conflicts_with = "at")]
    no_position: bool,
    /// false moves pictures of papers out of the photo library, true in
    #[arg(long)]
    photo: Option<bool>,
    /// Go back to the time and position the file gives
    #[arg(long)]
    reset: bool,
}

impl Change {
    /// The members that were given.
    fn body(self) -> Map<String, Value> {
        let members = [
            ("favorite", self.favorite.map(Value::from)),
            ("taken_at", self.taken_at.map(Value::from)),
            ("shift_minutes", self.shift.map(Value::from)),
            ("position", self.at),
            ("remove_position", self.no_position.then_some(true.into())),
            ("is_photo", self.photo.map(Value::from)),
            ("reset", self.reset.then_some(true.into())),
        ];
        let given = members.into_iter();
        given
            .filter_map(|(key, value)| Some((key.to_string(), value?)))
            .collect()
    }
}

#[derive(Clone, Copy)]
pub struct Switch(bool);

fn on_off(raw: &str) -> Result<Switch, String> {
    match raw {
        "on" => Ok(Switch(true)),
        "off" => Ok(Switch(false)),
        _ => Err("expected on or off".into()),
    }
}

fn position(raw: &str) -> Result<Value, String> {
    let parsed = raw.split_once(',').and_then(|(lat, lon)| {
        let number = |text: &str| text.trim().parse::<f64>().ok();
        Some(json!({ "lat": number(lat)?, "lon": number(lon)? }))
    });
    parsed.ok_or_else(|| "expected latitude,longitude".into())
}

impl Api {
    pub(super) async fn query(&self, path: &str, params: &[(&str, String)]) -> Result<Value> {
        self.json(self.request(Method::GET, path).query(params))
            .await
    }

    pub async fn photo(&self, command: PhotoCommand) -> Result<Value> {
        match command {
            PhotoCommand::List {
                filter,
                limit,
                cursor,
            } => {
                let mut params = filter.query();
                params.push(("limit", limit.to_string()));
                params.extend(cursor.map(|c| ("cursor", c)));
                self.query("/api/photos", &params).await
            }
            PhotoCommand::Albums => self.get("/api/photos/albums").await,
            PhotoCommand::Months { filter } => {
                self.query("/api/photos/months", &filter.query()).await
            }
            PhotoCommand::Status => self.get("/api/photos/status").await,
            PhotoCommand::Show { id } => self.get(&format!("/api/photos/{id}")).await,
            PhotoCommand::Image { id, size, output } => {
                self.save(&format!("/api/photos/{id}/image?size={size}"), &output)
                    .await
            }
            PhotoCommand::Set { ids, change } => {
                let mut body = change.body();
                body.insert("ids".into(), json!(ids));
                self.patch("/api/photos", Value::Object(body)).await
            }
            other => self.people(other).await,
        }
    }

    async fn people(&self, command: PhotoCommand) -> Result<Value> {
        let group = |id: &str| format!("/api/faces/groups/{id}");
        match command {
            PhotoCommand::People {
                unnamed,
                hidden,
                limit,
                offset,
            } => {
                let mut params = super::page_query(limit, offset, None);
                params.push(("hidden", hidden.to_string()));
                params.extend(unnamed.then(|| ("named", "false".to_string())));
                self.query("/api/faces/groups", &params).await
            }
            PhotoCommand::Faces { group_id } => {
                let path = format!("{}/faces?limit=1000", group(&group_id));
                self.get(&path).await
            }
            PhotoCommand::Name {
                group_id,
                name,
                party,
            } => {
                let body = json!({ "name": name, "party_id": party });
                self.patch(&group(&group_id), body).await
            }
            PhotoCommand::Unname { group_id } => {
                let body = json!({ "remove_name": true });
                self.patch(&group(&group_id), body).await
            }
            PhotoCommand::HidePerson { group_id } => {
                self.patch(&group(&group_id), json!({ "hidden": true }))
                    .await
            }
            PhotoCommand::ShowPerson { group_id } => {
                self.patch(&group(&group_id), json!({ "hidden": false }))
                    .await
            }
            PhotoCommand::Same { group_id, other_id } => {
                let path = format!("{}/merge", group(&group_id));
                self.post(&path, json!({ "other_id": other_id })).await
            }
            PhotoCommand::Different { group_id, other_id } => {
                let path = format!("{}/distinct", group(&group_id));
                self.post(&path, json!({ "other_id": other_id })).await
            }
            PhotoCommand::Move {
                face_ids,
                group,
                party,
                name,
            } => {
                let body = json!({ "face_ids": face_ids, "group_id": group, "party_id": party, "name": name });
                self.post("/api/faces/move", body).await
            }
            PhotoCommand::Recognize { state } => {
                let request = self.request(Method::PUT, "/api/faces/settings");
                self.json(request.json(&json!({ "enabled": state.0 })))
                    .await
            }
            PhotoCommand::ForgetFaces => self.delete("/api/faces").await,
            _ => self.get("/api/faces/questions").await,
        }
    }

    pub async fn map(&self, command: MapCommand) -> Result<Value> {
        match command {
            MapCommand::Places { kind, party } => {
                let given = [("kind", kind), ("party_id", party)].into_iter();
                let params: Vec<_> = given.filter_map(|(k, v)| Some((k, v?))).collect();
                self.query("/api/map/places", &params).await
            }
            MapCommand::Photos { zoom, filter } => {
                let mut params = filter.query();
                params.push(("zoom", zoom.to_string()));
                self.query("/api/map/photos", &params).await
            }
            MapCommand::Search { query, online } => {
                let params = [("query", query), ("online", online.to_string())];
                self.query("/api/map/search", &params).await
            }
            MapCommand::Pin { address, at } => {
                let request = self.request(Method::PUT, "/api/map/pins");
                self.json(request.json(&json!({ "address": address, "position": at })))
                    .await
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Cli, Command};
    use super::*;
    use clap::Parser;

    #[test]
    fn a_change_sends_only_what_was_given() {
        let cli = Cli::parse_from([
            "readur-cli",
            "photo",
            "set",
            "1",
            "2",
            "--at",
            "-33.86,151.2",
            "--shift",
            "-60",
        ]);
        let Command::Photo(PhotoCommand::Set { ids, change }) = cli.command else {
            panic!("not set")
        };
        assert_eq!(ids, ["1", "2"]);
        assert_eq!(
            Value::Object(change.body()),
            json!({ "position": { "lat": -33.86, "lon": 151.2 }, "shift_minutes": -60 })
        );
        assert!(Cli::try_parse_from(["readur-cli", "photo", "set", "1"]).is_err());
    }

    #[test]
    fn a_name_or_a_record_is_needed() {
        let parse = |args: &[&str]| {
            let start = ["readur-cli", "photo", "name", "group"];
            Cli::try_parse_from(start.iter().chain(args)).is_ok()
        };
        assert!(parse(&["Mai"]));
        assert!(parse(&["--party", "id"]));
        assert!(!parse(&[]));
        assert!(!parse(&["Mai", "--party", "id"]));
    }
}
