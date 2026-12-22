# The AI assistant

Optional. The rest of the app works without it.

## Set it up

1. Make a key with a provider. You pay that provider directly.
   - Anthropic: [platform.claude.com](https://platform.claude.com)
   - OpenAI: [platform.openai.com](https://platform.openai.com)
   - Google Gemini: [aistudio.google.com](https://aistudio.google.com)
2. Open **Assistant**, choose **Add a key**, and paste it. The app recognises the provider from the
   key, or you can choose it.
3. **Test and add** asks the provider which models the key may use. That sends nothing from your
   projects.

Add as many keys as you like. The chosen one answers new conversations. The app never changes
provider by itself: if you remove the chosen key, you have to choose another. A conversation keeps
the key it started with.

| Provider | Model to begin with |
| --- | --- |
| Anthropic | `claude-opus-5-6` |
| OpenAI | `gpt-6.3-astra` |
| Google | `gemini-3.6-flash` |

**Test and choose model** lists the others. With recent Claude models, Anthropic may answer with
another of its own models if the chosen one declines (its
[fallback feature](https://platform.claude.com/docs/en/build-with-claude/refusals-and-fallback)).
Claude Opus 5.6 needs 30 days of data retention at Anthropic.

## What is sent

Nothing, until you have seen it and pressed **Send**. The first message holds your question, basic
instructions, and:

| You ask about | Sent |
| --- | --- |
| The project | Names of branches and changed files, and recent commit messages. No file contents |
| Changes, a commit, a branch | The above, and the changed lines |
| A clash or a file | The above, and that file |

Later questions in the same conversation add only your words.

- Likely passwords and keys are replaced with `[hidden secret]`. The app can miss some.
- Files such as `.env` and private keys are never included.
- Names of commit authors, and where the project is on your computer, are not included.
- Long files are shortened. The preview says so.
- OpenAI and Google are asked not to store the conversation. Each provider's own terms still apply.

## What it can do

It answers, and can suggest one step: commit, create, switch or combine branches, set work aside,
get updates, upload, hide files, or settle a clash. A suggestion opens the same preview as your own
actions, and nothing happens unless you approve it. It has no way to approve, to discard work, or
to read files that you didn't include.

Text inside a project could try to mislead it. That is why it can only suggest: read the preview.
It can also simply be wrong.
