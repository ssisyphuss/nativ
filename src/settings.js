const { invoke } = window.__TAURI__.core;

const apiKeyInput = document.getElementById("api-key");
const shortcutInput = document.getElementById("shortcut");
const toneSelect = document.getElementById("tone");
const variantSelect = document.getElementById("english-variant");
const saveBtn = document.getElementById("save-btn");
const saveStatus = document.getElementById("save-status");

// Load current config
async function loadConfig() {
  const config = await invoke("get_config");
  apiKeyInput.value = config.api_key;
  shortcutInput.value = config.shortcut;
  toneSelect.value = config.tone;
  variantSelect.value = config.english_variant;
}

// Shortcut recording
let recording = false;

shortcutInput.addEventListener("click", () => {
  recording = true;
  shortcutInput.value = "키 조합을 누르세요...";
  shortcutInput.style.borderColor = "var(--accent)";
});

shortcutInput.addEventListener("keydown", (e) => {
  if (!recording) return;
  e.preventDefault();

  const parts = [];
  if (e.metaKey) parts.push("Cmd");
  if (e.ctrlKey) parts.push("Ctrl");
  if (e.altKey) parts.push("Alt");
  if (e.shiftKey) parts.push("Shift");

  const key = e.key;
  if (!["Meta", "Control", "Alt", "Shift"].includes(key)) {
    parts.push(key.length === 1 ? key.toUpperCase() : key);
    shortcutInput.value = parts.join("+");
    shortcutInput.style.borderColor = "";
    recording = false;
  }
});

shortcutInput.addEventListener("blur", () => {
  if (recording) {
    // Restore previous value if cancelled
    recording = false;
    shortcutInput.style.borderColor = "";
    loadConfig();
  }
});

// Save config
saveBtn.addEventListener("click", async () => {
  try {
    const newConfig = {
      api_key: apiKeyInput.value,
      shortcut: shortcutInput.value,
      tone: toneSelect.value,
      english_variant: variantSelect.value,
    };
    await invoke("save_config_cmd", { newConfig });
    saveStatus.classList.add("show");
    setTimeout(() => saveStatus.classList.remove("show"), 2000);
  } catch (err) {
    saveStatus.textContent = "저장 실패: " + (typeof err === "string" ? err : err.message);
    saveStatus.style.color = "var(--error)";
    saveStatus.classList.add("show");
    setTimeout(() => {
      saveStatus.classList.remove("show");
      saveStatus.textContent = "설정이 저장되었습니다";
      saveStatus.style.color = "";
    }, 3000);
  }
});

window.addEventListener("DOMContentLoaded", loadConfig);
