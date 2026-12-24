# AI Analysis, Groups and Links

Once a document's text is extracted, Readur can have a language model read it and fill in what you would otherwise type yourself: a proper name, a summary, the type, who it is from, its date, its language, labels, and links to related documents. The model can run on your own hardware or at a cloud provider.

Analysis is optional. Without a provider, documents are stored, read and searchable as before, and everything on this page can be filled in by hand, over the [API](swagger-ui-guide.md), over [MCP](mcp-guide.md) or with [`readur-cli`](administration/cli-tools.md#readur-cli).

## What happens to a new document

1. **Upload.** A file that is already stored is recognised by its content and not stored twice.
2. **Text.** The text is extracted, with OCR where needed, in the [languages you chose](multi-language-ocr-guide.md).
3. **Analysis.** The text goes to the active provider, which answers in a fixed form that is checked before anything is saved:
    - **Name**: suggested, or applied if you allow automatic renaming. The name of the uploaded file is kept as *Original file name*.
    - **Summary, type, sender, date, language**.
    - **Labels**: yours first; new ones only if you allow it.
    - **Mentions**: people, organisations, places, topics, and reference numbers such as invoice or contract numbers. [People and organisations](people-and-organisations.md) get a record, and what the document states about them is proposed for it.
4. **Links.** Readur, not the model, links documents that mention the same reference number or several of the same uncommon names. Each link says what the two have in common, so a model cannot invent one.

The **Overview** tab of a document shows the result.

## Set up a provider

Administrators add providers under **Settings → AI analysis**. One provider is in use at a time; **Test** has it read a sample invoice.

| Kind | Address when left empty | Use it for |
|------|-------------------------|------------|
| Ollama | `http://localhost:11434` | A model on your own hardware |
| OpenAI-compatible | `https://api.openai.com/v1` | OpenAI, Gemini, OpenRouter, vLLM, LM Studio, llama.cpp and anything else with that API |
| Anthropic | `https://api.anthropic.com` | Claude models |

With a cloud provider, the text of every analysed document is sent to that provider, except [identity, health and bank papers](people-and-organisations.md#papers-that-stay-at-home) unless you allow it. With a local model, nothing leaves your network.

### A small local model

Install [Ollama](https://ollama.com), fetch a model of 2 to 4 billion parameters that knows your language, and enter its name as the model:

```bash
ollama pull qwen3:4b
```

From the Readur container, Ollama on the same computer is at `http://host.docker.internal:11434`. On Linux this needs one more line in the `readur` service of `docker-compose.yml`:

```yaml
extra_hosts:
  - "host.docker.internal:host-gateway"
```

Ollama must also listen on more than `localhost` (`OLLAMA_HOST=0.0.0.0`); keep its port closed to the outside, as it has no password.

A small model is right most of the time, not always. Leave automatic renaming off until you have seen its suggestions, and check amounts and dates that matter against the document.

### Options

| Option | Meaning |
|--------|---------|
| Characters read per document | Of a longer document, only the start and the end are read. Small models do best with 8,000 to 16,000 |
| Analyse new documents automatically | Off: only when you ask, per document or with **Analyse remaining** |
| Rename documents automatically | Off: the name is only suggested |
| Create new labels | Off: only labels you already have are assigned |
| Look for facts about people and organisations | Off: names are still linked, but no facts are proposed |
| Also send private papers | Only for providers outside your network. Off: such papers are not analysed |

API keys are stored in the database as they are, so protect its backups. They are never shown again, and changing a provider's address removes its key.

## Your corrections win

Whatever you enter yourself, analysis leaves alone from then on. Empty a field to let it be filled in again. A link or a label you remove is not made again. Your own key/value fields are never touched.

### Train a model on your documents

Every analysed document, with your corrections applied, can be exported as JSON lines: the text the model reads and the answer it should have given.

```bash
readur-cli training-data > training.jsonl
```

Use the file to fine-tune a small model with the tool of your choice, then add the result as a provider. The file contains the text of your documents; treat it like the documents themselves.

## When the provider fails

A provider that is out of reach, overloaded or out of quota is left alone, for as long as it asks or for longer each time up to 15 minutes, and the documents wait without losing an attempt. A document the provider fails on lets the others go first and is tried again over about half a day. An answer that cannot be used is asked for up to three times.

## Groups

A group is a folder of shortcuts. The document itself exists only once, however many groups it is in; renaming or correcting it shows everywhere, and taking it out of a group never deletes it.

- **Create** a group with **Add** in the bar at the top, or with the folder button next to **Groups** on the **Documents** page. Groups can be nested.
- **File documents** by ticking them in **Documents** or search and choosing **Add to group**, or from a document's **Overview** tab.
- **Delete** a group and only the shortcuts in it, and the groups nested in it, are gone.

A group shows what is filed directly in it, not what is in its nested groups.
