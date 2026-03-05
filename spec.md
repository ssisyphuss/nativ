# Nativ — Spec

## Overview
macOS tray app that translates Korean→English or reviews English naturalness via a global shortcut popup.

- **Tech Stack**: Tauri 2 (Rust + Vanilla JS)
- **Translation Engine**: OpenAI API (`gpt-4.1-nano`)

---

## Modes

### Translate Mode (Korean input detected)
- Trigger: Selected text contains >30% Korean characters
- Action: Translate to natural English (American or Australian variant)
- Output: Streaming text displayed in real-time (typing effect)
- Copy: Manual via Copy button

### Review Mode (English input detected)
- Trigger: Selected text is primarily English
- Action: Score naturalness (0-10) and suggest improvements
- Response format: JSON `{"score": N, "suggestion": "...", "explanation": "..."}`
- Score behavior:
  - **0**: Gibberish/not English → "Hmm, that doesn't look like English!", no Copy button
  - **1-9**: Show suggestion + explanation, Copy button available
  - **10**: Natural enough → "Good enough!", no Copy button

## API Parameters
- Model: `gpt-4.1-nano`
- `temperature: 0.0`, `max_tokens: 256`, `stream: true`
- Review mode adds `response_format: {"type": "json_object"}`

## UI

### Popup Window
- Size: 420 x 240px
- Style: Glassmorphism (transparent background, backdrop blur 20px, no decorations)
- Position: Top-right of the monitor where cursor is located
- Always on top, no focus steal

### Action Bar (after completion)
- **Copy** (accent color): Copies result to clipboard — hidden for score 0/10
- **Done**: Auto-dismiss timer (fill shrinks over 5s), click to close immediately
- Mouse hover: Pauses auto-dismiss

### Score Display (Review mode)
- Color bar: red (0-3), orange (4-6), green (7-10)
- Sections: Naturalness score, Suggestion, Why

## Settings
| Setting | Default | Options |
|---------|---------|---------|
| API Key | (empty) | User input |
| Shortcut | Cmd+Shift+T | User-defined key combo |
| Tone | casual | casual, business, academic |
| English Variant | american | american, australian |

Storage: `~/.config/nativ/config.json`

## Session Management
- Each shortcut press increments `session_id` (AtomicU64)
- In-flight API streams abort if superseded
- Unique popup label per session (`popup-{id}`) prevents window creation conflicts

## Text Capture
- AppleScript: menu-click Copy → read clipboard → restore original clipboard

## Future Considerations
- [ ] Alternative expression suggestions (translation mode)
- [ ] Translation history / review
- [ ] Full document translation
- [ ] Translation memory / glossary
- [ ] Windows/Linux support
