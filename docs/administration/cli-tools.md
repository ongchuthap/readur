# Command-Line Tools Reference

## Overview

Readur has three kinds of command-line tools:

- **The `readur` binary**, which is the server. Besides starting the server it has two maintenance subcommands. In the Docker image it is `/app/readur`.
- **[`readur-cli`](#readur-cli)**, a client for people, scripts and AI agents. It talks to a running server with an API key, from any computer. In the Docker image it is on `PATH`.
- **Developer and admin tools** in `src/bin/`. They are not part of the Docker image; build and run them from a source checkout with Cargo.

**Available CLI Tools:**

| Command | Purpose |
|---------|---------|
| `readur serve` | Start the web server (the default when no subcommand is given) |
| `readur reset-admin-password` | Reset the admin user's password |
| `readur rotate-jwt-secret` | Replace the JWT signing key stored in the database |
| `readur-cli` | Upload, search, organise and download documents from a shell |
| `migrate_to_s3` | Move documents stored on the local filesystem to S3 |
| `enqueue_pending_ocr` | Add documents with pending OCR status to the OCR queue |
| `batch_ingest` | Import every file in a directory for one user |
| `debug_pdf_extraction` | Compare text extraction methods on one PDF |
| `test_metadata` | Print the metadata extracted from a few test files |
| `analyze-webdav-performance` | Turn a WebDAV stress test metrics file into a report |

## readur

```text
Readur document management system

Usage: readur [COMMAND]

Commands:
  serve                 Start the Readur web server (default)
  reset-admin-password  Reset the admin user's password
  rotate-jwt-secret     Replace the JWT signing key stored in the database (signs out every session)
  help                  Print this message or the help of the given subcommand(s)

Options:
  -h, --help  Print help
```

All settings come from environment variables (see the [configuration reference](../configuration-reference.md)); there are no command-line options for settings. Every subcommand reads the database settings (`DATABASE_URL` or the `POSTGRES_*` variables).

In the Docker image the working directory is `/app` and `/app` is not on `PATH`, so call the binary as `/app/readur` inside a container.

## readur-cli

**Purpose:** Work with a Readur server from a shell or a script, with everything the owner of the API key can do and nothing more. Answers are JSON on standard output; a failure is explained on standard error with exit code 1.

Create a key under **Settings → API keys**, then:

```bash
export READUR_URL=https://readur.example.com
export READUR_API_KEY=readur_pat_XXXXXXXX
readur-cli upload hoa-don.pdf --language vie --language eng
readur-cli search "hoa don tien dien"
readur-cli list --type "Quyết định" --from "Thủ tướng Chính phủ" --since 2026-01-01
readur-cli party create person "Nguyễn Văn An" --fact birth.date=12/3/1948
```

| Command | Purpose |
|---------|---------|
| `upload` | Upload files, optionally into a `--group` and with an OCR `--language` |
| `search`, `list` | Find documents, optionally in a `--group`, of a `--type`, `--from` an issuer, with a `--signer`, `--number` or `--name`, dated `--since` and `--until` a day, or `--due-within` some days |
| `show`, `text` | A document's metadata, links and groups; its extracted text |
| `download` | Save the original file (`-o`, `-` for standard output) |
| `set` | Rename a document or change its metadata (`--name`, `--summary`, `--type`, `--number`, `--correspondent`, `--date`, `--due`, `--signer`, `--language`, `--meta key=value`); an empty value clears a field |
| `delete` | Move a document to the trash |
| `trash` | `list`, `restore`, `purge`, `empty`: [deleted documents](../user-guide.md#deleted-documents) |
| `check` | `start`, `status`, `stop`, `findings`, `replace`, `accept`, `remove-left-over`: [whether every stored file is there and undamaged](../backup-recovery.md#checking-the-stored-files) |
| `analyze` | Analyse a document again, or with `--all` every one not analysed yet |
| `link`, `unlink` | Link two documents, or remove a link |
| `group` | `list`, `create`, `update`, `delete`, `add`, `remove` ([groups](../ai-analysis.md#groups)) |
| `filter` | `list`, `open`, `save`, `rename`, `delete`: [saved filters](../advanced-search.md#saved-filters), which fill themselves |
| `rule` | `list`, `add`, `on`, `off`, `run`, `delete`: [rules](../advanced-search.md#rules), what is done by itself to documents that match |
| `similar` | The documents most like one |
| `duplicate` | `list`, `near`, `same`, `different`: exact copies, and [papers that may be stored twice](../similar-documents.md) |
| `labels` | List labels |
| `label` | `suggest`, `accept`, `refuse`, `status`, `learn`, `mode`: [labels learned from yours](../labels-and-organization.md#labels-readur-learns) |
| `party` | [People and organisations](../people-and-organisations.md): `list`, `show`, `create`, `add-fact`, `services`, `recognise` and `accounts` for online accounts, `of` and `link` for documents, `review`, `settle`, `accept`, `reject`, `merge`, `dates`, `import`, `export` and more |
| `diagram` | [Who has to do with whom](../who-is-linked.md): `around`, `document`, `family`, `connection`, `evidence`, `groups`, `names`, `mentions`, `me`, `hide`, `status`, `on`, `off` and more |
| `photo` | [Photos and the people in them](../photos-and-map.md): `list`, `months`, `albums`, `status`, `show`, `image`, `set`, `people`, `faces`, `name`, `questions`, `same`, `different`, `move`, `recognize`, `forget-faces` and more |
| `map` | [The map](../photos-and-map.md#the-map): `places`, `photos`, `search`, `pin` |
| `training-data` | Export analysed documents for [fine-tuning a model](../ai-analysis.md#train-a-model-on-your-documents) |
| `api` | Call any other endpoint, for example `readur-cli api GET /api/settings` |

`readur-cli help` and `readur-cli help <command>` list every option. Unlike over MCP, `delete` needs no server setting: give an agent a key of an account that may lose what it can delete.

To build it from a source checkout run `cargo build --release --bin readur-cli`.

## reset-admin-password

**Purpose:** Reset the admin user's password when locked out or for credential rotation.

This is a subcommand of the main `readur` binary, not a separate tool.

### Usage
```bash
readur reset-admin-password
```

### Environment Variables

| Variable | Description | Default |
|----------|-------------|---------|
| `ADMIN_USERNAME` | Username of the account to reset | `admin` |
| `ADMIN_PASSWORD` | New password to set (at least 8 characters; shorter values are rejected) | A random 24-character password, printed to the terminal |

The account must already exist; otherwise the command fails with `Admin user '<name>' not found`. An empty `ADMIN_PASSWORD` counts as unset.

In a container, the variables set in the container's environment apply. The repository's `docker-compose.yml` passes `ADMIN_USERNAME` and `ADMIN_PASSWORD` from your `.env` file; if `ADMIN_PASSWORD` is set there, that value is used instead of a random one.

### Examples

#### Docker Compose
```bash
# Random password (when ADMIN_PASSWORD is empty in the container environment)
docker compose exec readur /app/readur reset-admin-password

# Specific password
docker compose exec -e ADMIN_PASSWORD="a-new-long-password" readur /app/readur reset-admin-password

# Different account
docker compose exec -e ADMIN_USERNAME="alice" readur /app/readur reset-admin-password
```

#### Binary or source deployments
```bash
readur reset-admin-password

ADMIN_PASSWORD="a-new-long-password" readur reset-admin-password

# From a source checkout
cargo run --release --bin readur -- reset-admin-password
```

#### Kubernetes
```bash
# The Deployment is named after the Helm release
kubectl exec deploy/readur -- /app/readur reset-admin-password

kubectl exec deploy/readur -- env ADMIN_PASSWORD="a-new-long-password" /app/readur reset-admin-password
```

### Example Output
```text
🔑 RESET ADMIN PASSWORD
============================================================

==============================================
  ADMIN PASSWORD RESET SUCCESSFUL
==============================================

Username: admin
Password: xK9mP2nQ7rT4wY6zA3cF8gH1

⚠️  SAVE THESE CREDENTIALS IMMEDIATELY!
⚠️  This password will not be shown again.

==============================================
```

The configuration loader prints its own lines between the header and the result box.

### Security Notes

- Pass the password through `ADMIN_PASSWORD`, never as a command-line argument (there is none).
- The password is printed to the terminal, not written to the logs.
- Requires database connectivity.

## rotate-jwt-secret

**Purpose:** Replace the JWT signing key that Readur generated and stored in the database.

### Usage
```bash
readur rotate-jwt-secret

# In a container
docker compose exec readur /app/readur rotate-jwt-secret
```

The command stores a new random key in the database and prints:

```text
✅ A new JWT signing key was stored in the database.
   Restart every running Readur server to load it. All existing sessions
   are then invalid and users have to sign in again.
```

Running servers keep using the old key until they are restarted. When `JWT_SECRET` is set (non-empty), it takes precedence over the stored key; the command then warns that the stored key is not used and that you have to change `JWT_SECRET` and restart instead. It fails if the server has never been started against the database (migrations not applied yet).

## migrate_to_s3

**Purpose:** Copy documents stored on the local filesystem into the S3 bucket and update their database records. The procedure is described in the [Storage Migration Guide](./storage-migration.md).

The tool is not in the Docker image. Run it from a source checkout with the same environment as the server (`DATABASE_URL` or `POSTGRES_*`, `UPLOAD_PATH`, and the `S3_*` settings with `S3_ENABLED=true` or `STORAGE_BACKEND=s3`), on a machine where the document files are readable at the paths stored in the database.

### Usage
```bash
cargo run --release --bin migrate_to_s3 -- [OPTIONS]

# or, after cargo build --release --bin migrate_to_s3
./target/release/migrate_to_s3 [OPTIONS]
```

### Command Options

| Option | Description |
|--------|-------------|
| `-d`, `--dry-run` | Log the documents that would be migrated and exit without changing anything. Still requires working database and S3 connections |
| `--delete-local` | Delete the local file, thumbnail and processed image of each document after uploading it |
| `-l`, `--limit <N>` | Migrate at most N documents (default: all) |
| `-u`, `--user-id <ID>` | Only migrate documents owned by this user (UUID) |
| `--enable-rollback` | On the first failed document, undo every migration of this run (restore database paths, delete the uploaded S3 objects) and exit with status 1 |
| `--resume-from <ID>` | Start at this document (oldest first), skipping older ones. The tool exits with an error if the ID does not exist |
| `-h`, `--help` | Print help |

The tool goes through every document whose path does not start with `s3://`, oldest first, fetching them in pages of 500. Documents already in S3 are never selected, so running the tool again picks up only what is left: new documents and earlier failures.

### Behaviour

- Exits with status 1 if S3 is not enabled, the S3 bucket cannot be listed, or the database is unreachable.
- Without `--enable-rollback`, a failed document is recorded and the run continues; the exit status is 0.
- Writes `migration_state.json` to the working directory every 10 migrated documents and at the end, and `rollback_errors.json` if a rollback had errors. The tool never reads these files back.
- Rollback does not restore local files deleted by `--delete-local`.
- The log level is fixed at `info`; `RUST_LOG` has no effect on this tool.

### Examples

```bash
# Preview
cargo run --release --bin migrate_to_s3 -- --dry-run

# Migrate everything, undo this run if any document fails
cargo run --release --bin migrate_to_s3 -- --enable-rollback

# One user's documents, at most 5000 of them
cargo run --release --bin migrate_to_s3 -- --user-id 3f6c1e2a-8d4b-4c1e-9a77-2b1f0c9d5e10 --limit 5000

# Migrate and delete the local copies
cargo run --release --bin migrate_to_s3 -- --delete-local
```

## enqueue_pending_ocr

**Purpose:** Add documents whose OCR status is `pending` but which are not in the OCR queue.

### Usage
```bash
RUST_LOG=info cargo run --release --bin enqueue_pending_ocr
```

The tool takes no arguments. It reads the server's database and storage settings, then selects documents with `ocr_status = 'pending'`, a file path, no OCR queue entry, and a MIME type of `image/*`, `application/pdf` or `text/plain`. Each is queued with a priority based on its size (10 for up to 1 MB, 8 up to 5 MB, 6 up to 10 MB, 4 up to 50 MB, 2 above). Afterwards it logs the queue statistics (pending, processing, failed, completed today). A running Readur server picks the queued documents up.

Without `RUST_LOG`, only errors are printed; set `RUST_LOG=info` to see what it does.

## batch_ingest

**Purpose:** Import every file in a directory as documents of one user and queue them for OCR.

### Usage
```bash
cargo run --release --bin batch_ingest -- <DIRECTORY> --user-id <UUID> [--monitor]
```

| Argument | Description |
|----------|-------------|
| `<DIRECTORY>` | Directory to ingest files from (required) |
| `-u`, `--user-id <UUID>` | User the documents are assigned to (required) |
| `-m`, `--monitor` | After ingestion, monitor the OCR queue progress |

Uses the server's database and storage settings from the environment.

## debug_pdf_extraction

**Purpose:** Run each PDF text extraction method on one file and show what Readur would pick.

### Usage
```bash
cargo run --release --bin debug_pdf_extraction -- <pdf_file_path>
```

It runs `pdftotext -layout`, `ocrmypdf --sidecar` and direct extraction on the file, prints the word count and the first characters of each result, and ends with an `Expected result:` line. `pdftotext` and `ocrmypdf` must be installed.

## test_metadata

**Purpose:** Developer check of metadata extraction.

```bash
cargo run --bin test_metadata
```

It takes no arguments. It reads `test_files/portrait_100x200.png`, `test_files/single_page_v14.pdf`, `test_files/comprehensive_text.txt` and `test_files/test_format.json` relative to the working directory (run it from the repository root), skips files that are missing, and prints the extracted metadata as JSON.

## analyze-webdav-performance

**Purpose:** Analyze a WebDAV stress test metrics file (used in CI).

```bash
cargo run --bin analyze-webdav-performance -- --metrics-file <FILE> [--output-format <FORMAT>] [--output-file <FILE>]
```

| Option | Description |
|--------|-------------|
| `--metrics-file <FILE>` | Stress test metrics JSON file (required) |
| `--output-format <FORMAT>` | `json`, `markdown` (default) or `github-summary` |
| `--output-file <FILE>` | Write the report to this file instead of stdout |

Exit status: 0 for a healthy or warning result, 1 for a critical result, 2 if the health is unknown.

## Environment Variables

The tools read the same environment variables as the server; the full list is in the [configuration reference](../configuration-reference.md). The ones most relevant here:

| Variable | Purpose |
|----------|---------|
| `DATABASE_URL` | PostgreSQL connection string (or use the `POSTGRES_*` variables) |
| `UPLOAD_PATH` | Local storage directory |
| `S3_ENABLED` | `true` to enable S3 storage (required by `migrate_to_s3`) |
| `S3_BUCKET_NAME` | Bucket name |
| `S3_ACCESS_KEY_ID` | Access key ID |
| `S3_SECRET_ACCESS_KEY` | Secret access key |
| `S3_REGION` | Region (default `us-east-1`) |
| `S3_ENDPOINT_URL` | Custom endpoint for S3-compatible services, for example `https://s3.example.com` (alias: `S3_ENDPOINT`) |
| `ADMIN_USERNAME` | Account reset by `reset-admin-password` |
| `ADMIN_PASSWORD` | Password set by `reset-admin-password` |
| `RUST_LOG` | Log filter (not used by `migrate_to_s3`) |
| `RUST_BACKTRACE` | `1` or `full` to print backtraces on errors |

**Security Warning:** Do not put secrets such as `S3_SECRET_ACCESS_KEY` directly on a shared command line, where they can show up in shell history and process lists. Export them in the environment or load them from a file.

## Troubleshooting

### Tool not found in the container
Only `/app/readur` is in the Docker image. Build the other tools from a source checkout (see each section).

### Database connection errors
Check that `DATABASE_URL` (or the `POSTGRES_*` variables) points at the same database as the server and that the database is reachable from where you run the tool.

### Getting help
```bash
docker compose exec readur /app/readur --help
cargo run --release --bin migrate_to_s3 -- --help
cargo run --release --bin batch_ingest -- --help
```

`enqueue_pending_ocr`, `debug_pdf_extraction` and `test_metadata` have no `--help` option.

## Security Considerations

- Run these tools only as an administrator with access to the database credentials.
- `migrate_to_s3` state files contain document IDs, user IDs and file paths.
- Back up the database and uploads before running tools that change data (`migrate_to_s3`, `batch_ingest`, `enqueue_pending_ocr`).
