//! Rules, shared by the REST routes and the MCP tools.

pub mod worker;

use uuid::Uuid;

use crate::{
    db::rules::{RuleWrite, MAX_RULES},
    errors::ApiError,
    knowledge::name_template,
    models::{
        rule::{CreateRule, PreviewRule, Rule, RuleActions, RuleExample, RulePreview, UpdateRule},
        User,
    },
    services::{
        knowledge::{bad_request, internal, one_line_name},
        saved_filters::check_query,
        search::fuzzy_threshold_for,
    },
    AppState,
};

const MAX_TARGETS: usize = 50;
const EXAMPLES: i64 = 5;

/// The actions as stored: their labels and groups are the user's, and there is at least one.
async fn checked(
    state: &AppState,
    user: &User,
    mut actions: RuleActions,
) -> Result<RuleActions, ApiError> {
    for ids in [&mut actions.label_ids, &mut actions.group_ids] {
        ids.sort_unstable();
        ids.dedup();
        if ids.len() > MAX_TARGETS {
            return Err(bad_request(format!(
                "A rule adds at most {MAX_TARGETS} labels and {MAX_TARGETS} groups"
            )));
        }
    }
    let template = actions.rename.take().filter(|t| !t.trim().is_empty());
    actions.rename = template
        .map(|t| name_template::check(&t))
        .transpose()
        .map_err(bad_request)?;
    if actions == RuleActions::default() {
        return Err(bad_request(
            "The rule needs something to do: labels, groups, a name or a notification",
        ));
    }
    let labels = state.db.user_owns_labels(&actions.label_ids, user.id).await;
    if !labels.map_err(|e| internal("check the labels", e))? {
        return Err(bad_request("One of the labels does not exist"));
    }
    for group in &actions.group_ids {
        let owned = state.db.user_owns_group(*group, user.id).await;
        if !owned.map_err(|e| internal("check the groups", e))? {
            return Err(bad_request("One of the groups does not exist"));
        }
    }
    Ok(actions)
}

fn saved(outcome: anyhow::Result<RuleWrite>) -> Result<Rule, ApiError> {
    match outcome.map_err(|e| internal("save the rule", e))? {
        RuleWrite::Saved(rule) => {
            worker::wake();
            Ok(rule)
        }
        RuleWrite::NotFound => Err(ApiError::NotFound),
        RuleWrite::NameTaken => Err(ApiError::Conflict {
            message: "A rule with this name already exists".into(),
        }),
        RuleWrite::TooMany => Err(bad_request(format!(
            "At most {MAX_RULES} rules can be kept"
        ))),
    }
}

pub async fn create(state: &AppState, user: &User, mut new: CreateRule) -> Result<Rule, ApiError> {
    new.name = one_line_name(&new.name, "rule").map_err(bad_request)?;
    check_query(&new.query)?;
    new.actions = checked(state, user, new.actions).await?;
    saved(state.db.create_rule(user.id, &new).await)
}

pub async fn update(
    state: &AppState,
    user: &User,
    id: Uuid,
    mut change: UpdateRule,
) -> Result<Rule, ApiError> {
    if let Some(name) = &mut change.name {
        *name = one_line_name(name, "rule").map_err(bad_request)?;
    }
    if let Some(query) = &change.query {
        check_query(query)?;
    }
    if let Some(actions) = change.actions.take() {
        change.actions = Some(checked(state, user, actions).await?);
    }
    saved(state.db.update_rule(user.id, id, &change).await)
}

/// Has the rule go through every document that matches now.
pub async fn run_again(state: &AppState, user: &User, id: Uuid) -> Result<Rule, ApiError> {
    let rule = state.db.redo_rule(user.id, id).await;
    let rule = rule.map_err(|e| internal("run the rule", e))?;
    worker::wake();
    rule.ok_or(ApiError::NotFound)
}

/// What a rule would find, and call the documents, now. Changes nothing.
pub async fn preview(
    state: &AppState,
    user: &User,
    preview: PreviewRule,
) -> Result<RulePreview, ApiError> {
    check_query(&preview.query)?;
    let template = preview.rename.filter(|t| !t.trim().is_empty());
    if let Some(template) = &template {
        name_template::check(template).map_err(bad_request)?;
    }
    let request = preview.query.request(EXAMPLES, 0);
    let found = async {
        let db = &state.db;
        let fuzzy = fuzzy_threshold_for(state, user, &request).await?;
        let role = crate::models::UserRole::User;
        let count = db
            .count_search_documents(user.id, role, &request, fuzzy)
            .await?;
        let ids = db
            .search_ids(user.id, &request, fuzzy, EXAMPLES, |_| {})
            .await?;
        anyhow::Ok((
            count,
            db.names_by_template(template.as_deref(), &ids).await?,
        ))
    };
    let (document_count, named) = found.await.map_err(|e| internal("try out the rule", e))?;
    let examples = named
        .into_iter()
        .map(|(document_id, name, new_name)| RuleExample {
            document_id,
            name,
            new_name,
        })
        .collect();
    Ok(RulePreview {
        document_count,
        examples,
    })
}
