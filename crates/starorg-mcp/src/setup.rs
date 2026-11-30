//! Copy-and-paste prompts that have Claude connect to this server.
//!
//! A person pastes one into Claude Code, which runs the steps itself, or into the Claude chat
//! app, which cannot run commands and walks the person through them. The prompts never ask Claude to download or install
//! anything, and the server they connect is local and read-only. `docs/mcp.md` shows the
//! stdio prompt word for word (a test keeps the two the same).

/// The name the server is registered under in a client.
pub const SERVER_NAME: &str = "starorg-codex";

/// `claude mcp add` for the app's or `mcp --http`'s server.
pub fn claude_code_http(url: &str, token: &str) -> String {
    format!(
        "claude mcp add --transport http {SERVER_NAME} {url} --header \"Authorization: Bearer {token}\""
    )
}

/// For the command line server (`starorg-codex mcp`, stdio): set up once, works until removed.
pub const STDIO_PROMPT: &str = "\
Set up the StarOrg Codex MCP server for me in Claude Code. It answers questions about my Star Citizen game data from the files on this computer. It is local and read-only and makes no network request.

Do these steps in order and tell me what each one showed:

1. Run `starorg-codex --version`. If the command is not found, stop and tell me to install the StarOrg Codex command line tool from https://github.com/voidput/starorg-codex/releases/latest and to put it on my PATH. Do not download or install anything yourself.
2. Run `starorg-codex channels`. It lists the Star Citizen installs it found (LIVE, PTU, ...). If it finds none, ask me for the folder that contains LIVE and use it as `--game-dir \"<folder>\"` in step 4.
3. Run `claude mcp list`. If a server named `starorg-codex` is already there and connected, skip step 4.
4. Run `claude mcp add --scope user starorg-codex -- starorg-codex mcp` (with a game folder from step 2: `claude mcp add --scope user starorg-codex -- starorg-codex --game-dir \"<folder>\" mcp`).
5. Run `claude mcp list` again and check that `starorg-codex` shows as connected. If it does not, show me the error and stop.
6. Tell me to start a new Claude Code session (or run `/mcp`) so the tools load. Then I can ask things like \"where do I get the FS-9?\" or \"what changed in ships between LIVE and PTU?\".

Good to know: the first question about a game build reads the game files once and can take up to a minute; later answers are fast. To undo all of this: `claude mcp remove starorg-codex`.
";

/// For the Claude chat app (Claude Desktop). It cannot run commands, so it walks the person
/// through the steps: find the tool's full path, add the server to the app's config file,
/// restart, check. The command line server over stdio: set up once, no token.
pub const CHAT_PROMPT: &str = "\
Help me connect the StarOrg Codex MCP server to this Claude desktop app. It answers questions about my Star Citizen game data from the files on this computer. It is local and read-only and makes no network request.

You cannot run commands on my computer, so walk me through it one step at a time and wait for my answer before the next step:

1. Ask me to open a terminal (Windows: PowerShell) and run `starorg-codex --version`, then `where.exe starorg-codex` on Windows or `which starorg-codex` on Linux, and to paste both answers. If the command is not found, tell me to install the StarOrg Codex command line tool from https://github.com/voidput/starorg-codex/releases/latest and stop there.
2. Ask me to open the app's config file: the Claude menu, Settings, the Developer tab, Edit Config. The file is `claude_desktop_config.json` (Windows: `%APPDATA%\\Claude`, Linux: `~/.config/Claude`). Ask me to paste what is in it now; it may be empty.
3. Give me the whole new file to paste back. Keep everything that was there and add one entry under `mcpServers`: `\"starorg-codex\": {\"command\": \"<the full path from step 1>\", \"args\": [\"mcp\"]}`. On Windows write every backslash in the path twice. It must be valid JSON.
4. Tell me to save the file, quit the Claude app completely (also from the system tray) and start it again.
5. Tell me how to check: in a new chat, the button with the plus sign under the message box, then Connectors: `starorg-codex` should be listed. Then I ask \"use starorg-codex: status\" and you should get an answer that lists my game channels.
6. If it is not listed, ask me for the last lines of `mcp-server-starorg-codex.log` (Windows: `%APPDATA%\\Claude\\logs`, Linux: `~/.config/Claude/logs`) and help me fix it.

Good to know: this works in the Claude desktop app only; claude.ai in a web browser cannot reach a server on my computer. The first question about a game build reads the game files once and can take up to a minute. To undo it, remove the `starorg-codex` entry from the config file and restart the app.
";

/// For a server that is already running over HTTP (the app's switch, or `mcp --http`): the
/// address and token are in the prompt, and change when that server starts again.
pub fn http_prompt(url: &str, token: &str) -> String {
    let add = claude_code_http(url, token);
    format!(
        "\
Connect Claude Code to my StarOrg Codex MCP server. It is running on this computer right now and answers questions about my Star Citizen game data. It is local and read-only.

Do these steps in order and tell me what each one showed:

1. Run `claude mcp list`. If a server named `{SERVER_NAME}` is already there, run `claude mcp remove {SERVER_NAME}` first: its address and token change every time the server starts.
2. Run this exactly:
   {add}
3. Run `claude mcp list` again and check that `{SERVER_NAME}` shows as connected. If it does not, tell me to check that the server is still switched on, show me the error and stop.
4. Tell me to start a new Claude Code session (or run `/mcp`) so the tools load. Then I can ask things like \"where do I get the FS-9?\" or \"what changed in ships between LIVE and PTU?\".

Good to know: the token in step 2 is a password for this one run of the server; do not post it anywhere. When the server is switched off and on again, I need to give you a new copy of this prompt. The first question about a game build reads the game files once and can take up to a minute. To undo all of this: `claude mcp remove {SERVER_NAME}`.
"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The guide shows the stdio and chat prompts word for word.
    #[test]
    fn the_guide_carries_the_prompts() {
        let guide = include_str!("../../../docs/mcp.md").replace("\r\n", "\n");
        for (name, prompt) in [("STDIO_PROMPT", STDIO_PROMPT), ("CHAT_PROMPT", CHAT_PROMPT)] {
            assert!(
                guide.contains(prompt.trim_end()),
                "docs/mcp.md no longer matches setup::{name}; copy it in again"
            );
        }
    }

    #[test]
    fn the_http_prompt_names_this_run_and_nothing_else() {
        let p = http_prompt("http://127.0.0.1:4000/mcp", "abc123");
        assert!(p.contains(
            "claude mcp add --transport http starorg-codex http://127.0.0.1:4000/mcp --header \"Authorization: Bearer abc123\""
        ));
        assert!(p.contains("claude mcp remove starorg-codex"));
        // Neither prompt asks for a download or an install by the assistant.
        for text in [p.as_str(), STDIO_PROMPT, CHAT_PROMPT] {
            assert!(!text.contains("curl") && !text.contains("npx"), "{text}");
        }
    }
}
