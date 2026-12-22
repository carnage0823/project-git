# The AI assistant

Optional. The rest of the app works without it.

Open **Assistant** and choose at the top who answers:

| Who | Needs | Good for |
| --- | --- | --- |
| Your own Claude Code or Codex | The program, installed and signed in. No key | Building, and big questions about the code |
| A free AI on this computer | [Ollama](https://ollama.com) with a downloaded model. No key, no account | Help with Git, without anything leaving the computer |
| Anthropic, OpenAI or Google | A key | Help with Git, with stronger answers |

## Your own agent

**Start** opens your own, unchanged program in a terminal inside the panel, in the folder of the
open project. It uses the sign-in and the plan limits it already has. The app never sees or copies
that sign-in: it only passes on what you type and what the agent prints.

- It works as in any terminal. It can read and change the project by itself, and asks you in its own
  way. The preview before sending, the hidden secrets and the approvals below don't apply to it.
- It keeps running while the panel is closed or another project is open. **Stop** ends it, and so
  does quitting the app. **Continue the last conversation** picks up where it was.
- Help buttons such as **Explain** start the agent with that question. If it is already running, the
  question is typed in and sent, unless the agent is asking you something or you have typed something
  yourself. Then you press Enter.
- **Suggest a message** has the agent read your changes and put a commit message in the box. It never
  replaces what you typed, and you decide whether to commit. With a key or a free AI, choose
  **Use this message** under the answer.
- Claude Code started here can also see the project's state in the app, and ask for your approval in
  the window. It gets a connection of its own, with a code that is never saved. Codex has to be
  connected once, under **More**, **Advanced**.
- F6 leaves the terminal with the keyboard. The button with two arrows makes the panel larger.

## A free AI on this computer

Install Ollama, download a model in it, and choose **Use Ollama** under **AI keys**. The app talks
only to `127.0.0.1:11434`, and leaves out the models that Ollama runs on its own servers. The rest
of this page applies here too.

## Use a key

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
