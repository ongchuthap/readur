# Advanced Search Guide

This guide describes exactly what Readur's search does: which text it looks at, the four search modes, the filters you can combine with them, and the search API. Every example query and request in this guide is run by Readur's test suite (`tests/integration_search_docs_examples_tests.rs`), so the results described here are the results you get.

## Table of Contents

- [What Search Looks At](#what-search-looks-at)
- [Search Modes](#search-modes)
- [Filters](#filters)
- [Sorting and Paging](#sorting-and-paging)
- [Search API](#search-api)
- [Troubleshooting](#troubleshooting)

## What Search Looks At

A search query is matched against a document's **text**: the text extracted from the file (`content`) and its OCR text. Words and boolean operators are matched at document level, across both texts together, so one word may be found in the content and another in the OCR text. Phrases must lie within one text, the content alone or the OCR text alone: this covers phrase mode, quoted `"phrases"` and `<->` / `<N>` chains in boolean mode, and words PostgreSQL splits into parts (such as `e-mail`). Matching ignores accents: `hoa don` finds `hóa đơn`, and so does `hoá đơn`. It uses PostgreSQL full-text search and English word endings are left off (`invoices` finds `invoice`, `approved` finds `approve`). No word is skipped as too common: without accents, the English words that searches usually skip are Vietnamese ones (`do` is `đỏ`, `an` is `ăn`), so `sổ đỏ` finds only documents with both words, and `the invoice` only those that contain `the` as well.

Only the start of an extremely long text is searched: PostgreSQL holds about a megabyte of distinct words per document, which takes a book of many thousand pages or a table with hundreds of thousands of different numbers.

The query also looks at the name of the document, without its ending: a search for `pdf` does not find every PDF. It does **not** search labels, file types, sources, sizes or dates, and there is no field syntax for them or for names: `filename:invoice`, `label:urgent`, `type:pdf`, `source:webdav`, `size:>10MB` or `date:2024` are searched as ordinary words and will not do what they look like. To narrow a search by kind of paper, issuer, number, file type, label, OCR status, source or date, or to the name alone, use the [filters](#filters).

You can search with an empty query when at least one filter is set; otherwise a query needs at least 2 characters (and at most 1000).

## Search Modes

Choose the mode with the mode switch in the library's search help (the **?** button next to the search box), with `search_mode` on `GET /api/search/enhanced`, or with `search_mode` on the MCP `enhanced_search` tool. The default is **simple**.

| Mode (UI name) | `search_mode` | Matches documents whose text |
|----------------|---------------|------------------------------|
| All words | `simple` | contains every word of the query, anywhere, in any order |
| Exact phrase | `phrase` | contains the query's words next to each other, in order |
| Operators | `boolean` | satisfies the query's AND / OR / NOT / phrase / prefix expression |
| Similar spelling | `fuzzy` | contains a word (or run of words) spelled like the query, within your fuzzy search threshold |

### Simple Search (All Words)

Every word of the query must appear somewhere in the document's text. Words are stemmed, but a word must match a whole (stemmed) word: there is no partial matching, typo tolerance or synonym expansion. Punctuation and operator symbols have no meaning in this mode.

```
budget 2024                          # Both words, anywhere: finds "annual budget for 2024 approved"
budgets approved                     # Stemmed: finds the same document
the invoice                          # "the" is a word like any other: both words must be there
inv                                  # No partial matching: finds nothing, although "invoice" exists
contract -draft                      # Operators are ignored: finds the document with both "contract" and "draft"
```

### Phrase Search (Exact Phrase)

The query's words must appear next to each other and in the given order (words are stemmed as in simple mode). Double quotes are not needed and are ignored. Snippets highlight the whole phrase as one range; when stemming means the phrase does not appear in the text as typed, its words are highlighted individually.

```
total due                            # Finds "... 17 total due 300", but not "due total in reverse"
due total                            # Finds "due total in reverse" only
"total due"                          # Quotes are ignored: the same as total due
annual budget                        # Finds both annual budget documents
```

### Fuzzy Search (Similar Spelling)

Fuzzy mode looks for the stretch of a document's text that is spelled most like the query, word by word, using PostgreSQL trigram word similarity (`pg_trgm` `word_similarity`: the share of the query's three-letter groups found in that stretch, from 0 to 1). A document matches when that score reaches your **fuzzy search threshold** (Settings, Search configuration; 0.5 unless you change it). Only the closest stretch counts, so document length does not matter: a misspelled word finds a 5000-word document containing the right word just as it finds a one-line one. Results are ranked by the score, so the query's own spelling (1.0) ranks above near misses.

Fuzzy mode compares letters, not words: there is no stemming, accents count, and quotes and operators are ordinary characters. A slip changes a larger share of a short word than of a long one, and swapped letters (`reciept`) change more three-letter groups than a wrong or missing letter, so they need a lower threshold. Raising the threshold towards 1.0 accepts only spellings closer to the query (1.0: the exact spelling); lowering it lets more through, and below about 0.3 unrelated long documents start to match on chance letter overlap. Settings below 0.1 are treated as 0.1. Snippets highlight the words of the document that matched within your threshold, so a near miss is highlighted where it occurs; only the first 512 KiB of each text (content and OCR text) is scanned for them.

```
invoce                               # Finds every document containing "invoice" (it scores 0.57 against "invoice")
waranty card                         # Finds "warranty card"
purchse order                        # Finds both documents with "purchase order"
reciept                              # Finds nothing at 0.5 (it scores 0.38 against "receipt"); finds both receipts at a threshold of 0.35
```

### Boolean Search (Logical Operators)

**Best for**: Complex queries with multiple conditions and precise control

Choose the **Operators** mode in the library search (or pass `search_mode=boolean` to `GET /api/search/enhanced`, or `search_mode: "boolean"` to the MCP `enhanced_search` tool). Readur parses the query and turns it into a PostgreSQL `to_tsquery`, so the operators below are the only syntax with a special meaning; everything else is a search word.

| Syntax | Meaning |
|--------|---------|
| `budget 2024`, `budget & 2024`, `budget AND 2024` | Both words. Words written next to each other are joined with AND |
| `invoice \| receipt`, `invoice OR receipt` | Either word |
| `contract !draft`, `contract NOT draft`, `contract -draft` | Leave a word out. A minus only negates when it is attached to what follows: `e-mail` is one word, and the lone minus in `contract - draft` is ignored |
| `(budget \| financial) & 2024` | Parentheses group. AND binds tighter than OR, so `invoice \| receipt paid` means `invoice \| (receipt & paid)` |
| `"total due"` | Exact phrase: the words in this order, next to each other. `-"draft copy"` and `NOT (draft \| copy)` leave out a phrase or a group |
| `inv*`, `inv:*` | Prefix: every word starting with `inv` (invoice, inventory) |
| `total <-> due`, `invoice <2> 17` | Followed by: `due` right after `total`, or `17` two words after `invoice` |

`AND`, `OR` and `NOT` work in any case (`and`, `Or`); to search for one of them as a word, put it in quotes. Words are stemmed, so `invoices` also finds `invoice`. There is no `NEAR`, `XOR`, leading wildcard (`*report`) or single-character wildcard (`doc?ment`): those characters are treated as part of the word or dropped.

**Examples**:
```
budget 2024                          # Both "budget" and "2024"
budget AND 2024                      # The same, with the keyword
invoice | receipt                    # Either "invoice" or "receipt"
invoice OR receipt                   # The same, with the keyword
contract !draft                      # "contract" but not "draft"
contract NOT draft                   # The same, with the keyword
contract -draft                      # The same, with a leading minus
(budget | financial) & 2024          # Either word, and "2024"
marketing (campaign OR strategy)     # "marketing" and either "campaign" or "strategy"
invoice | receipt paid               # "invoice", or both "receipt" and "paid"
"total due"                          # The exact phrase "total due"
inv*                                 # Words starting with "inv"
total <-> due                        # "due" directly after "total"
invoice <2> 17                       # "17" two words after "invoice"
```

**Advanced Boolean Examples**:
```
# Completed project documents that are not drafts
project (final | completed | approved) !draft

# Financial documents, leaving out anything personal
(invoice OR receipt OR budget) NOT personal

# Signed or approved purchase orders, leaving out cancelled ones
"purchase order" (approved | signed) -cancel*
```

**Malformed queries**: a boolean search never fails because of its syntax. Operators with nothing to act on are ignored, empty groups are dropped, and an unclosed parenthesis or quote is closed at the end of the query:
```
invoice &                            # Same as: invoice
(invoice | receipt                   # Same as: (invoice | receipt)
"total due                           # Same as: "total due"
```

### Wildcard Search

In boolean mode, a trailing `*` (or `:*`) matches every word starting with what comes before it:

```
proj*           # Matches "project", "projects", "projection"
```

Leading wildcards (`*report`) and single-character wildcards (`doc?ment`) are not supported. For approximate matches, use fuzzy search.

### Exclusion Operators

In boolean mode, `!`, `NOT` or an attached `-` leave a word, phrase or group out:

```
invoice -draft                 # Invoices but not drafts
budget NOT personal            # Budget documents excluding personal
proposal !(archive | old)      # Proposals mentioning neither "archive" nor "old"
```

Simple mode searches for all the words you type and ignores these operators.

## Filters

Filters narrow a search (or the whole library, with no query) by properties of the document rather than its text. They are combined with AND: a document must pass every filter that is set. Within one filter, a document must match any of the listed values. In the library, filters are in the filter strip above the document list; in the API they are query parameters of `GET /api/search` and `GET /api/search/enhanced`.

| Filter | API parameter | Values |
|--------|---------------|--------|
| File type | `file_types` | Comma-separated families of formats: `pdf`, `image`, `office`, `text` and `other` |
| MIME type | `mime_types` | Comma-separated MIME types, e.g. `application/pdf,image/png`. API only |
| Labels | `label_ids` | Comma-separated label IDs; matches documents carrying any of them. An invalid ID is a 400 error |
| Labels by name | `tags` | Comma-separated label names (exact, case-sensitive) |
| OCR status | `ocr_status` | One of `pending` (also documents without a status), `processing`, `completed`, `failed` |
| Source | `source_ids` | Comma-separated source (connection) IDs |
| Source kind | `source_types` | Comma-separated source types such as `webdav`, `local_folder`, `s3`, `email`; `direct_upload` also matches every document that did not come from a source |
| Added between | `created_from`, `created_to` | RFC 3339 timestamps, both inclusive. `created_from` may not be later than `created_to` |
| Kind of paper | `document_types` | Kinds as shown on the document, separated by `\|`, e.g. `Quyết định\|Thông tư`. Capitals do not count, and accents only when the value has some: `quyet dinh` finds "Quyết định", while `Hùng` does not find "Hưng" |
| Issued by | `correspondents` | People or organisations, separated by `\|`, compared like the kind of paper |
| Signed by | `signers` | People, separated by `\|`, compared like the kind of paper |
| Number | `document_number` | Any part of the number. Capitals, accents and the marks between the parts do not count: `1953 qd ttg` finds "1953/QĐ-TTg" |
| Name | `name` | Words the file name must all contain, in any order, with or without accents |
| Dated between | `dated_from`, `dated_to` | The date on the paper as `YYYY-MM-DD`, both inclusive. Documents without a date never match |
| The last days | `added_within_days`, `dated_within_days` | A number of days, for a window that moves with today |
| Due | `due_within_days` | A number of days: the [deadline](ai-analysis.md#what-readur-reads-without-a-model) of the paper is today or in the next so many days |

There are no size filters, and no filters on modification or access time.

### Saved filters

**Save filter**, beside the filters, keeps what is on screen under a name: the words searched for, the filters and the order. A saved filter works like a group that fills itself. It appears beside the documents with the number of documents that match now, and a new document is in it as soon as it matches. Pick **Last 30 days** rather than a start date to keep a window that moves with today. Saving under a name in use changes that filter. Deleting a filter never touches a document.

Programs reach saved filters at `/api/saved-filters` ([API reference](api-reference.md#saved-filters)), over [MCP](mcp-guide.md#saved-filters) and with `readur-cli filter`.

### Rules

A rule does something by itself to every document that matches a filter. **Settings → Rules** lists them; **Make a rule from it**, in the menu of a saved filter, starts one with that filter.

| A rule can | Details |
|------------|---------|
| Add labels | A label you took off a document is not put back |
| File in groups | The document itself stays where it is |
| Name the document | From a template such as `{date} {type} {number} - {subject}`. What is not known is left out with the marks around it. A name you gave by hand is kept |
| Notify you | Under the bell. With the filter **Due**, a reminder of deadlines |

- A rule is applied once to each document, after its text was read (and a model, if there is one, has looked at it). What you change afterwards stays.
- A rule is for documents added from then on, unless **Also for documents already here** is ticked. **Run for all matching documents** goes through all of them again.
- Rules are applied in the order they were made. When two of them name a document, the later one wins.
- When you change the deadline of a document, rules with the filter **Due** are for it again.
- Labels, groups and names a rule gave stay when the rule is changed or deleted.

The parts of a name are `{date}`, `{year}`, `{month}`, `{due}`, `{type}`, `{number}`, `{issuer}`, `{signer}`, `{subject}` and `{name}`, the name the file arrived with.

Programs reach rules at `/api/rules` ([API reference](api-reference.md#rules)), over [MCP](mcp-guide.md#rules) and with `readur-cli rule`.

## Sorting and Paging

Without a sort, `GET /api/search/enhanced` (and the library, when **Relevance** is chosen) orders results by relevance: full-text rank in simple, phrase and Operators mode, word similarity in fuzzy mode, with ties broken by newest first. `GET /api/search` always orders newest first unless a sort is given.

- `sort_by`: `created_at`, `updated_at`, `filename`, `file_size`, `ocr_status`, `mime_type`, `ocr_confidence`, `document_date` (the date on the paper) or `due_date` (its deadline)
- `sort_order`: `asc` or `desc` (default `desc`)
- `limit`: results per page, 1 to 1000 (default 25)
- `offset`: results to skip (default 0)

## Search API

All search endpoints take a bearer token and only return documents the caller may see (their own; administrators see every document).

| Endpoint | What it does |
|----------|--------------|
| `GET /api/search` | Simple-mode search, newest first by default, without snippets or ranking |
| `GET /api/search/enhanced` | Search in any mode, ranked by relevance, with highlighted snippets |
| `GET /api/search/facets` | The caller's MIME types, kinds of paper, issuers, signers and label names, with document counts, for building filters |
| `GET /api/search/timeline` | The number of matching documents per month (`YYYY-MM`), for the same parameters as a search |

Parameters of `GET /api/search` and `GET /api/search/enhanced`, besides the filters and sorting above:

- `query`: the search text (see [What Search Looks At](#what-search-looks-at))
- `search_mode`: `simple` (default), `phrase`, `boolean` or `fuzzy`; `GET /api/search` always searches in simple mode
- `include_snippets`: whether to return snippets (default `true`, enhanced search only)
- `snippet_length`: approximate snippet size in bytes, 1 to 2000 (default 200)

Spaces and other reserved characters in a parameter value must be URL-encoded (`%20` for a space).

### Example Requests

These requests run against a library of four documents: a PDF with the text "invoice for march" (added 2024-03-10, OCR completed, labelled Finance), a PNG "scanned invoice" (2024-06-01, OCR pending, from a WebDAV source), a text file "contract signed" (2025-01-05, OCR failed, labelled Finance, from a local folder) and a PDF "contract draft" (2023-11-20, OCR processing, from a WebDAV source).

```
GET /api/search/enhanced?query=invoice                                    # Both invoices
GET /api/search/enhanced?query=invoice&mime_types=application/pdf         # Only the PDF invoice
GET /api/search/enhanced?query=contract&ocr_status=failed                 # The signed contract
GET /api/search/enhanced?label_ids=<label-id>                             # No query, only a filter: everything labelled Finance
GET /api/search/enhanced?query=contract&tags=Finance                      # The signed contract, filtering by label name
GET /api/search/enhanced?query=contract&source_types=webdav               # The draft contract
GET /api/search/enhanced?query=invoice&created_from=2024-05-01T00:00:00Z  # The PNG invoice, added after May 1st 2024
GET /api/search/enhanced?query=contract%20!draft&search_mode=boolean      # Operators mode: the signed contract
GET /api/search/enhanced?query=contract&sort_by=created_at&sort_order=asc # Both contracts, oldest first
GET /api/search?query=invoice&limit=1                                     # Basic search, newest first: the PNG invoice
```

### Response

Both search endpoints answer with this shape (one document shown, abbreviated values):

```json
{
  "documents": [
    {
      "id": "550e8400-e29b-41d4-a716-446655440000",
      "filename": "march_invoice.pdf",
      "original_filename": "march_invoice.pdf",
      "file_size": 2048,
      "mime_type": "application/pdf",
      "tags": [],
      "labels": [],
      "created_at": "2024-03-10T09:00:00Z",
      "updated_at": "2024-03-10T09:00:00Z",
      "source_id": null,
      "source_type": null,
      "has_ocr_text": true,
      "ocr_confidence": 95.5,
      "ocr_word_count": 3,
      "ocr_processing_time_ms": 1200,
      "ocr_status": "completed",
      "search_rank": 0.06,
      "snippets": [
        {
          "text": "invoice for march",
          "start_offset": 0,
          "end_offset": 17,
          "highlight_ranges": [{ "start": 0, "end": 7 }]
        }
      ],
      "glance": {
        "document_type": "Invoice",
        "correspondent": null,
        "document_date": "2024-03-08",
        "is_photo": false,
        "width": null,
        "height": null,
        "taken_at": null,
        "place": null
      }
    }
  ],
  "total": 1,
  "query_time_ms": 4,
  "suggestions": []
}
```

`total` is the number of matching documents across all pages. While a document is being OCRed, it also carries `ocr_progress_current` and `ocr_progress_total` (pages done and pages in total). `search_rank` and `snippets` are only filled by enhanced search. `glance` is what a card says besides the name, see [List Documents](api-reference.md#list-documents). `suggestions` are alternative queries (the query as a phrase, and with a trailing `*`) for queries longer than three characters.

## Troubleshooting

### No Results Found

- **Check the mode.** Phrase mode needs the words adjacent and in order; simple mode needs every word; fuzzy mode needs a word spelled within your fuzzy search threshold of the query; lower the threshold in Settings to tolerate more mistakes.
- **Check the filters.** Filters combine with AND, so one restrictive filter hides everything else. Clear them and add them back one at a time.
- **Whole words only.** Simple and phrase mode do not match parts of words: search `invoice`, not `inv`, or use the Operators-mode prefix `inv*`.
- **Field syntax is not supported.** `filename:`, `label:`, `type:` and similar are searched as plain words; use filters instead.
- **The text may not be extracted yet.** A document is only found by its text once OCR has completed. Filter by OCR status `pending`, `processing` or `failed` to find documents still without text, and retry OCR from the document's page if it failed.

### Too Many Results

- Add words (simple mode requires all of them) or use phrase mode.
- In Operators mode, leave out unwanted words with `!word`, `NOT word` or `-word`.
- Combine the query with filters, such as a file type, label or date range.

### OCR Errors in the Text

Scanned documents can contain misrecognised words ("irwoice" for "invoice"). Fuzzy mode finds such words in documents of any length when they are close enough to the query for your fuzzy search threshold (lower it in Settings for badly scanned documents). Otherwise search for another word that was recognised correctly, use an Operators-mode prefix (`inv*`), or improve the scan quality and retry OCR.

## Next Steps

- Explore [labels and organization](labels-and-organization.md) for better search categorization
- Set up [sources](sources-guide.md) for automatic content ingestion
- Review the [user guide](user-guide.md) for general search tips
- Check the [API reference](api-reference.md) for programmatic search integration
