# Similar documents and papers stored twice

Readur compares documents by what they say, on your server and without a language model.

## Others like this one

The **Overview** of a document lists up to ten documents that are most like it, the likeliest first. Rare words count more than common ones, and the same kind of paper from the same sender brings two documents a little closer. Documents you have linked with it are not repeated there.

## The same paper twice

A file that is stored already is recognised by its checksum and not stored again. That does not help when a sheet is scanned a second time, or when you have both a scan and the file it was printed from. Readur finds such pairs by their text and asks you about them, on the document itself and under **Needs attention > Duplicates**:

- **Open the other one** to compare them.
- **The same paper**: you are offered to delete one of the two. You can also keep both.
- **Not the same**: the pair is never asked about again.

Nothing is ever deleted or merged by itself.

### What is not taken for the same paper

Two monthly bills or two decisions written with one form are almost the same, word for word, and still two papers. So the numbers, dates, amounts and names have to agree too. Small differences that text recognition makes, a 0 for an O or a lost accent, do not count, as long as there are no more of them than its mistakes elsewhere in the text explain. Papers with different numbers of their own are never a pair.

That makes Readur careful: of two poor scans of one sheet it may say nothing.

These documents take no part:

- texts of fewer than 40 words, and texts that were recognised badly (less than 50% confidence),
- photos and other files without text.

A document is compared as soon as its text has been read, and again when it was read anew. After an upgrade the documents you already have are compared in the background, the newest first.

## For scripts and assistants

`GET /api/documents/{id}/similar` and `/api/documents/duplicates/near` in the [API reference](api-reference.md), `find_similar_documents` and `list_near_duplicates` over [MCP](mcp-guide.md), and `readur-cli similar` and `readur-cli duplicate` on the [command line](administration/cli-tools.md).
