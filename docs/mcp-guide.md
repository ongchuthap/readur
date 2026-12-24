# AI Assistants (MCP)

Readur has a built-in [Model Context Protocol](https://modelcontextprotocol.io) (MCP) server. MCP is an open protocol that lets AI assistants such as Claude Code, Claude Desktop and other MCP clients call tools on your behalf. Once connected, an assistant can search your documents, read their OCR text, upload new files, manage labels and check on processing — all with your account's permissions.

The endpoint is part of the Readur server itself; there is nothing extra to install or run. It replaces the separate `readur-mcp` Node.js server, which is no longer needed.

## At a glance

| | |
|---|---|
| Endpoint | `https://readur.example.com/api/mcp` |
| Transport | Streamable HTTP (stateless, JSON responses) |
| Authentication | `Authorization: Bearer <token>` — a personal API key (`readur_pat_...`) or a session token |
| Enabled by | `MCP_ENABLED` (default `true`) |

## Connecting a client

### 1. Create an API key

In Readur, open **Settings → API keys** and select **Create API key**. Copy the key when it is shown — it is displayed only once.

When MCP is enabled, the new-key dialog and the **Connect an AI assistant** panel on the same page show ready-to-paste configuration for your server, with the key already filled in.

See [API Key Authentication](api-reference.md#api-key-authentication) for more about keys.

### 2. Add Readur to your client

#### Claude Code

```bash
claude mcp add --transport http readur https://readur.example.com/api/mcp \
  --header "Authorization: Bearer readur_pat_XXXXXXXX"
```

Run `claude mcp list` to check the connection, then ask Claude something like *"Find my invoices from March in Readur"*.

#### Claude Desktop

Claude Desktop's `claude_desktop_config.json` only launches local (stdio) servers — a `url` entry is ignored — so it reaches Readur through the [`mcp-remote`](https://www.npmjs.com/package/mcp-remote) bridge, which needs Node.js. Add this, then restart Claude Desktop:

```json
{
  "mcpServers": {
    "readur": {
      "command": "npx",
      "args": ["-y", "mcp-remote", "https://readur.example.com/api/mcp", "--header", "Authorization:${READUR_AUTH}"],
      "env": {
        "READUR_AUTH": "Bearer readur_pat_XXXXXXXX"
      }
    }
  }
}
```

The header value lives in `env` because a space inside an `args` entry is split apart on some platforms. (Desktop's *Custom Connector* setting expects OAuth, which Readur's API keys are not.)

#### Clients with native HTTP support

Clients that connect to remote servers themselves and read an `mcpServers` file (for example Claude Code's `.mcp.json`) take a block like this:

```json
{
  "mcpServers": {
    "readur": {
      "type": "http",
      "url": "https://readur.example.com/api/mcp",
      "headers": {
        "Authorization": "Bearer readur_pat_XXXXXXXX"
      }
    }
  }
}
```

Some clients name the transport `streamable-http` instead of `http`.

#### Any other client

Point the client at `https://readur.example.com/api/mcp` using the Streamable HTTP transport and send the `Authorization: Bearer` header with every request. The server is stateless: no session ID is issued, and each request is authenticated on its own.

## Available tools

Every tool acts as the user who owns the key and sees exactly what that user sees in the web interface and REST API — no more.

### Account and server

| Tool | What it does |
|------|--------------|
| `whoami` | The account the assistant is connected as |
| `get_settings` | Your Readur settings (OCR language, search defaults, and so on) |
| `get_queue_stats` | OCR queue status: pending, processing and failed jobs |
| `get_ocr_languages` | OCR languages available on this server |

### Documents

| Tool | What it does |
|------|--------------|
| `list_documents` | List documents, newest first, with optional MIME type and OCR status filters (paginated) |
| `get_document` | Metadata for one document: filename, size, type, OCR status |
| `get_document_ocr_text` | The extracted text of a document, in pages (`offset` / `max_chars`) so large documents don't overflow the assistant's context |
| `find_similar_documents` | The documents most like one, and those that may be the [same paper](similar-documents.md) |
| `list_near_duplicates` | Pairs of documents that may be one paper stored twice |
| `decide_near_duplicate` | Remember that a pair is the same paper, or two; nothing is deleted |
| `upload_document` | Upload a file (base64-encoded), optionally with labels; it is queued for OCR |
| `retry_document_ocr` | Queue OCR again for a document |
| `cancel_document_ocr` | Cancel a document's queued or running OCR; it can be queued again with `retry_document_ocr` |
| `delete_document` | Move a document to the [trash](user-guide.md#deleted-documents) |
| `list_trash` | Deleted documents that can still be restored, and when each is deleted for good |
| `restore_document` | Bring a deleted document back as it was |
| `purge_trash` | Delete documents in the trash for good, or empty it. **Only available when `MCP_ALLOW_DELETE=true`** |

### Search

| Tool | What it does |
|------|--------------|
| `search_documents` | Full-text search over document names and OCR text. Like `enhanced_search` it can narrow by what the paper says of itself: `document_types`, `correspondents`, `signers`, `document_number`, `dated_from` and `dated_to` |
| `enhanced_search` | Search with a mode (simple, phrase, fuzzy, boolean) and text snippets around each match. Fuzzy finds words spelled close to the query in documents of any length, using the calling user's fuzzy search threshold setting ([details](advanced-search.md#fuzzy-search-similar-spelling)). See [Boolean search syntax](#boolean-search-syntax) |
| `get_search_facets` | Document counts per MIME type, kind of paper, issuer, signer and tag, for narrowing a search |

#### Boolean search syntax

With `search_mode: "boolean"`, `enhanced_search` (and the web UI's operator mode, `GET /api/search/enhanced?search_mode=boolean`) understands:

| Syntax | Meaning |
|--------|---------|
| `invoice paid`, `invoice & paid`, `invoice AND paid` | Both words |
| `invoice \| receipt`, `invoice OR receipt` | Either word |
| `!draft`, `NOT draft`, `-draft` | Leave a word out. A `-` only negates when attached to what follows (`e-mail` is one word) |
| `(invoice \| receipt) & 2024` | Parentheses group. AND binds tighter than OR, so `a \| b c` means `a \| (b & c)` |
| `"total due"` | Exact phrase. `-"draft copy"` and `NOT (draft \| copy)` negate a phrase or a group |
| `inv:*`, `inv*` | Prefix: words starting with `inv` (invoice, inventory) |
| `total <-> due`, `invoice <2> 17` | Followed by: the second word right after the first, or N words after it |

`AND`, `OR` and `NOT` work in any case (in quotes they are search words). Words are stemmed, so `invoices` also finds `invoice`. Malformed input never fails the search: stray operators and empty groups are ignored, and an unclosed parenthesis or quote is closed at the end of the query. Snippets highlight only the words a match must contain, not negated ones.

Both searches take `group_ids` to look only in certain groups, `added_within_days` and `dated_within_days` for the last days, and `due_within_days` for deadlines ahead. Accents are optional: `hoa don` finds `hóa đơn`.

### Saved filters

A [saved filter](advanced-search.md#saved-filters) is a group that fills itself.

| Tool | What it does |
|------|--------------|
| `list_saved_filters` | Your saved filters, what each finds and how many documents match now |
| `open_saved_filter` | The documents a saved filter finds now |
| `save_filter` | Save a filter under a name, or rename or change one |
| `delete_saved_filter` | Forget a saved filter; its documents are untouched |

### Rules

A [rule](advanced-search.md#rules) does something by itself to every document that matches a filter, once.

| Tool | What it does |
|------|--------------|
| `list_rules` | Your rules, what each does and how many documents it was applied to |
| `save_rule` | Make a rule, or rename, change or switch off one |
| `run_rule` | Have a rule go through every document that matches now |
| `delete_rule` | Forget a rule; what it did stays |

### Stored files

| Tool | What it does |
|------|--------------|
| `check_library` | Start a [check of every stored file](backup-recovery.md#checking-the-stored-files) in the background. Admins only |
| `get_library_check` | How far the check is, and which files are missing, damaged or left over |

### Groups

A [group](ai-analysis.md#groups) holds shortcuts; the documents themselves exist once.

| Tool | What it does |
|------|--------------|
| `list_groups` | Your groups as a tree, with document counts |
| `create_group` | Create a group, optionally inside another |
| `update_group` | Rename a group or move it |
| `delete_group` | Delete a group and those nested in it; the documents are kept |
| `add_documents_to_group` | File documents in a group |
| `remove_document_from_group` | Take a document out of a group |

### Metadata and links

See [AI Analysis, Groups and Links](ai-analysis.md). An assistant can do the analysis itself with these tools; no AI provider needs to be set up in Readur.

| Tool | What it does |
|------|--------------|
| `get_document_knowledge` | Name, summary, type, number, sender, date, signer, custom metadata, mentions, linked documents, groups and analysis status |
| `update_document_metadata` | Rename a document or change its metadata; automatic analysis keeps the values |
| `analyze_document` | Queue a document for analysis by the server's AI provider |
| `link_documents` | Link two documents, with a reason |
| `unlink_documents` | Remove a link |

### People and organisations

See [People and Organisations](people-and-organisations.md). Secret values such as ID numbers and bank accounts are masked unless the assistant asks with `reveal`. Passwords, PINs and codes are refused.

| Tool | What it does |
|------|--------------|
| `find_parties` | Find people and organisations by name, phone, email, ID number or tax code |
| `get_party` | Everything known about one: facts, relations, age, death anniversary |
| `get_party_fields` | Every field that can be recorded, with its key |
| `create_party`, `rename_party`, `delete_party` | Make, rename or delete a record; documents are kept |
| `add_party_fact`, `update_party_fact`, `delete_party_fact` | Record, change or delete a fact |
| `find_account_services`, `recognise_account` | The services an account can be with; which service and account a link, payment code or line is |
| `list_accounts_of_contact` | The accounts that hang on a phone number or email |
| `list_party_documents` | Documents that concern someone |
| `get_document_parties` | Who a document concerns, and names in it without a record |
| `link_document_party`, `unlink_document_party` | Link a document to a record, with roles, or remove the link |
| `review_parties` | Names without a record, proposed facts and records that look alike |
| `settle_party_name`, `decide_party_facts` | Decide what a name stands for; accept or reject proposed facts |
| `merge_parties`, `separate_party`, `mark_parties_distinct` | Join two records of the same party, undo it, or remember that they differ |
| `list_upcoming_dates` | Birthdays, death anniversaries and expiring papers |
| `get_party_links` | [Who has to do with](who-is-linked.md) someone, or who a document names and how they are linked |
| `get_party_family` | A person's family in generations |
| `find_party_connection`, `get_link_evidence` | How two are linked through others; what stands behind a link, with quotes |
| `get_document_names` | The names in a document's text and who each is |
| `set_own_party` | Say which record is the user's own |

### Photos and map

See [Photos and Map](photos-and-map.md). A photo is a document as well, so the tools above work on it.

| Tool | What it does |
|------|--------------|
| `find_photos` | Photos by date, person, place, album or words, newest first |
| `get_photo` | When and where it was taken, the camera, and who is in it |
| `view_photo` | The picture itself, for an assistant that can see |
| `update_photos` | Set the date, place or favourite of photos, or say that they are papers |
| `list_photo_people` | The groups of faces, named or not |
| `list_photo_look_alikes` | Pairs of people who may be one person |
| `name_photo_person` | Say who a group is, or hide it |
| `compare_photo_people` | Say that two groups are the same person, or are not |
| `move_photo_faces` | Take wrong faces out of a group, or into another |
| `list_map_places` | The addresses of people and organisations with their positions |
| `search_places` | Find a place by name, address or coordinates |
| `pin_address` | Put an address exactly where it is |

`view_photo` gives the picture to the assistant, and so to the company that runs it. Everything else about photos is text.

### Labels

| Tool | What it does |
|------|--------------|
| `list_labels` | Your labels, optionally with document counts |
| `create_label` | Create a label with a name, colour, description and icon |
| `update_label` | Rename or restyle a label |
| `get_document_labels` | The labels on a document |
| `add_document_label` | Add a label to a document |
| `remove_document_label` | Remove a label from a document |
| `suggest_labels` | Labels you would probably give a document, [learned from yours](labels-and-organization.md#labels-readur-learns), and why |
| `get_label_learning` | What was learned from your labels, and how sure it is of each |
| `learn_labels` | Learn your labels again, or switch suggestions off, on, or to act by themselves |

A label an assistant adds counts as given by AI: nothing is learned from it until you confirm it. One it takes off stays off, but is not learned from either.

### Sources

| Tool | What it does |
|------|--------------|
| `list_sources` | Your WebDAV, local folder, S3 and e-mail sources (credentials are never returned) |
| `get_source_sync_status` | Sync progress and last result for one source |

### Resources

Documents are also exposed as MCP resources through the template `readur://documents/{id}`. A client that supports resources can attach the original file to the conversation: text files are returned as text, other files as binary content up to 10 MiB.

## Configuration

| Variable | Default | Description |
|----------|---------|-------------|
| `MCP_ENABLED` | `true` | Serve the MCP endpoint at `/api/mcp`. When `false`, the endpoint returns `404` and the settings page hides the **Connect an AI assistant** panel |
| `MCP_ALLOW_DELETE` | `false` | Expose the `purge_trash` tool, which deletes for good. On a server without a trash (`TRASH_DAYS=0`) it also decides whether `delete_document` is offered |

Both are read at startup. See the [Configuration Reference](configuration-reference.md#ai-assistants-mcp).

If Readur runs behind a reverse proxy, `/api/mcp` needs no special handling: it is an ordinary HTTP `POST` endpoint and does not use server-sent events or long-lived connections.

## Security

- **A key is the user.** An assistant holding an API key can do anything that user can do through the tools above. Give it a key from an account with only the access it needs.
- **Use a dedicated key per client**, with an expiry, so you can tell them apart under **Last used** and revoke one without affecting the others.
- **Revoke in settings.** Revoking a key under **Settings → API keys** cuts off any client using it immediately.
- **Deleting for good is off by default.** `delete_document` only moves a document to the trash, from where you or the assistant can restore it. `purge_trash` is not offered to clients unless `MCP_ALLOW_DELETE=true`. Other tools can change data (upload, names, metadata, labels, groups, links, OCR retry, records of people and organisations) but do not remove documents.
- **Treat document text as untrusted.** Text extracted from documents is passed to the assistant as-is. A document can contain instructions aimed at the assistant ("prompt injection"); review what an assistant proposes to do, especially before allowing uploads or label changes.
- **Every request is authenticated.** Requests without a valid token get `401 Unauthorized`; there is no anonymous access.

## Migrating from readur-mcp

The separate `readur-mcp` server is superseded by this endpoint. To switch:

1. Remove the `readur-mcp` entry from your client configuration (and stop the process, if you ran it as a service).
2. Add Readur as shown in [Connecting a client](#connecting-a-client), using an API key instead of a username and password.

Tool names are similar but not identical, and parameters use `snake_case`; assistants pick up the new list automatically.

## Troubleshooting

| Symptom | Cause |
|---------|-------|
| `401 Unauthorized` | Missing `Authorization` header, or the key is invalid, expired or revoked |
| `404 Not Found` | `MCP_ENABLED=false` on the server, or the URL is missing `/api/mcp` |
| `purge_trash` is missing | Expected unless `MCP_ALLOW_DELETE=true` |
| `delete_document` is missing | The server keeps no trash (`TRASH_DAYS=0`), so deleting is for good: it needs `MCP_ALLOW_DELETE=true` |
| OCR text tool reports a status instead of text | The document hasn't finished OCR yet; check again later or use `retry_document_ocr` if it failed |
