# E-mail as a source

Readur can read a mailbox and keep the files attached to its messages: electronic invoices, bank statements, contracts, official letters. A mailbox is a [source](sources-guide.md) like a WebDAV server or a folder: it syncs on a schedule or when you press **Sync now**, and its documents are searched, labelled and read like any other.

Readur only reads. It never deletes a message, and unless you ask for it nothing in the mailbox changes: messages it has looked at stay unread.

## Which providers work

Readur signs in over IMAP with a user name and a password. There is no "Sign in with Google" or "Sign in with Microsoft" (OAuth).

| Provider | Server | Works | Password |
|----------|--------|-------|----------|
| Your own mail server, or your web host's | ask your provider | yes | the password of the mailbox |
| Gmail, Google Workspace | `imap.gmail.com` | yes, unless the administrator of a Workspace has switched it off | an [app password](#app-passwords); needs two-step sign-in |
| iCloud Mail | `imap.mail.me.com` | yes | an app-specific password |
| Yahoo Mail | `imap.mail.yahoo.com` | yes | an app password |
| Fastmail | `imap.fastmail.com` | yes | an app password |
| Outlook.com, Hotmail, Microsoft 365 | `outlook.office365.com` | **no** | Microsoft has switched off passwords for IMAP and only accepts OAuth |
| Proton Mail, Tuta | none | no direct IMAP access | Proton's paid Bridge program offers IMAP on the computer it runs on |

For a Microsoft mailbox, let it forward the messages you want to a mailbox that works.

### App passwords

An app password is a second password that you create for one program and can take back at any time. Look for it in the security settings of your mail account, usually after switching on two-step sign-in. Google shows its page at `myaccount.google.com/apppasswords`. Enter it without spaces.

## Adding a mailbox

1. Open **Sources**, add a connection and choose **Mailbox**.
2. Enter the server, the user name (usually the whole address) and the password. Leave the encryption on **TLS** and the port on 993 unless your provider says otherwise.
3. Press **Test connection**. Readur then lists the folders of the mailbox, and you tick those to read. Folders inside a folder are listed on their own.
4. Set what to take, and save.

### Encryption

- **TLS** (port 993) encrypts everything from the start.
- **STARTTLS** (port 143) begins in the clear and is encrypted before the password is sent. If the server does not offer it, Readur stops.
- **None** sends your password and your mail in the clear. Use it only for a mail server on the same machine or in your own network.

The certificate of the server is always checked. A server with a certificate of your own CA works once the system Readur runs on trusts that CA. In the Docker image, mount a file with all the CA certificates to trust and point `SSL_CERT_FILE` to it; it replaces the built-in list, for WebDAV sources too, so add your CA to a copy of `/etc/ssl/certs/ca-certificates.crt`.

## What is taken

A message is read when its sender and its subject match, and then every file attached to it is looked at.

| Setting | Meaning |
|---------|---------|
| Only from these senders | Part of the name or the address. One match is enough; empty takes everybody |
| Only with these words in the subject | One match is enough. Accents and capitals do not matter: `hoa don` finds "Hóa đơn" |
| Only files named, Never files named | Patterns such as `*.pdf` or `invoice*`; `*` stands for any text, `?` for one character |
| Look back at first | How old messages may be on the first sync, 30 days unless you change it. The day stays the same for later syncs, so nothing is missed when the server was off for a while. 0 reads the whole mailbox |
| Smallest picture | Pictures below this size (20 KB) are left out; they are mostly icons |
| Also take pictures in the text | Off: logos and signatures shown inside a message are left out |

Whatever these settings say, the limits of an upload apply: the [file types and the size](file-upload-guide.md) the server accepts. A ZIP file is only taken when `ALLOWED_FILE_TYPES` contains `zip`, and it is not unpacked. Files of forwarded messages count, but `winmail.dat`, which old versions of Outlook send, is not opened.

A file you already have is not added again, whatever it is called, and a document you deleted does not come back (it is on the list of [ignored files](sources-guide.md)).

When you change what is taken, the next sync looks at the messages again.

## Afterwards

By default messages stay as they are. You can have those whose files were taken **marked as read** or **moved to a folder** that exists in the mailbox. A few servers cannot move messages. There Readur puts a copy into the folder and marks the original as read, because taking it away would mean deleting it.

When marking or moving fails, the files are kept and Readur tries again in the next sync.

## On the document

The date of a document is that of the message. Its details show the sender, the address, the subject, the date and the folder of the message, and its path reads `INBOX/2026-12-01 Invoice November/invoice.pdf`.

## When something goes wrong

| Message | What to do |
|---------|-----------|
| The user name or the password is wrong | Check both. With two-step sign-in switched on you need an [app password](#app-passwords) |
| This provider wants an app password | Create one and enter it instead of your own password |
| This provider no longer lets programs sign in with a password | See [Which providers work](#which-providers-work) |
| Can't reach the mail server, or it did not answer | Check the name, the port and the encryption. TLS on port 143 and STARTTLS on port 993 do not work |
| The certificate isn't trusted | See [Encryption](#encryption). When it belongs to another address, use the server name your provider gives you |
| The stored password can no longer be read | The key it was encrypted with has changed. Enter the password again |

When the connection breaks off, Readur connects again and goes on. A message that cannot be read is listed under **Recent errors** of the source and does not stop the others. It is tried up to five times, with growing pauses. After that it is left alone until you retry it through `POST /api/source/errors/{failure_id}/retry`.

Readur numbers messages as the server does. If the server starts numbering anew, or a message moves to another folder that is read as well, it is recognised and not taken twice.

## The password

The password is stored encrypted (AES-256-GCM), never written to a log and never returned by the API. By default the key is made on first use and kept in the same database, which protects the password from anyone who sees the source but not from someone with a copy of the whole database. To keep them apart, set [`SOURCE_SECRETS_KEY`](configuration-reference.md#security-and-access-control) to a random value and keep it with your other secrets. After changing it, enter the passwords of your mailboxes again.

## Over the API

```http
POST /api/sources
Authorization: Bearer <token>
Content-Type: application/json
```

```json
{
  "name": "Invoices",
  "source_type": "email",
  "config": {
    "host": "imap.example.com",
    "username": "an@example.com",
    "password": "app password",
    "watch_folders": ["INBOX", "Invoices"],
    "from_contains": ["billing@"],
    "file_patterns": ["*.pdf", "*.xml"],
    "after_import": "mark_read",
    "auto_sync": true,
    "sync_interval_minutes": 60
  }
}
```

Everything but `host`, `username` and `password` may be left out. See the [API reference](api-reference.md#create-a-source).
