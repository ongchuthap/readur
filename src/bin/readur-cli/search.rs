//! `readur-cli search` and `list`: finding documents by their words and by what they are.

use clap::Args;

type Params = Vec<(&'static str, String)>;

#[derive(Args)]
pub struct Page {
    /// Only documents in this group
    #[arg(long)]
    group: Option<String>,
    #[arg(long, default_value_t = 25)]
    limit: u32,
    #[arg(long, default_value_t = 0)]
    offset: u32,
}

/// What a paper says of itself.
#[derive(Args)]
pub struct Paper {
    /// Only this kind of paper, e.g. "Quyết định"; repeat for several
    #[arg(long = "type")]
    types: Vec<String>,
    /// Only documents issued by this person or organisation; repeat for several
    #[arg(long = "from")]
    issuers: Vec<String>,
    /// Only documents signed by this person; repeat for several
    #[arg(long = "signer")]
    signers: Vec<String>,
    /// Only documents whose number contains this, e.g. 1953/QĐ-TTg
    #[arg(long)]
    number: Option<String>,
    /// Only documents whose file name contains every one of these words
    #[arg(long)]
    name: Option<String>,
    /// Only documents that carry this date (YYYY-MM-DD) or a later one
    #[arg(long)]
    since: Option<String>,
    /// Only documents that carry this date (YYYY-MM-DD) or an earlier one
    #[arg(long)]
    until: Option<String>,
}

#[derive(Args)]
pub struct SearchArgs {
    /// Words to look for; may be left out when an option narrows the search
    #[arg(default_value = "")]
    query: String,
    /// simple, phrase, fuzzy or boolean
    #[arg(long, default_value = "simple")]
    mode: String,
    #[command(flatten)]
    paper: Paper,
    #[command(flatten)]
    page: Page,
}

#[derive(Args)]
pub struct ListArgs {
    #[command(flatten)]
    paper: Paper,
    #[command(flatten)]
    page: Page,
}

impl Page {
    fn params(self) -> Params {
        super::page_query(self.limit, self.offset, self.group)
    }
}

impl Paper {
    fn params(self) -> Params {
        // Names contain commas, so the server splits these lists at bars.
        let list = |values: Vec<String>| (!values.is_empty()).then(|| values.join("|"));
        [
            ("document_types", list(self.types)),
            ("correspondents", list(self.issuers)),
            ("signers", list(self.signers)),
            ("document_number", self.number),
            ("name", self.name),
            ("dated_from", self.since),
            ("dated_to", self.until),
        ]
        .into_iter()
        .filter_map(|(key, value)| Some((key, value?)))
        .collect()
    }
}

impl SearchArgs {
    pub fn params(self) -> Params {
        let mut params = self.page.params();
        params.extend(self.paper.params());
        params.extend([("query", self.query), ("search_mode", self.mode)]);
        params
    }
}

impl ListArgs {
    pub fn params(self) -> Params {
        let mut params = self.page.params();
        params.extend(self.paper.params());
        params
    }
}
