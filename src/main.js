const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;

const modeLabel = document.getElementById("mode-label");
const statusText = document.getElementById("status-text");
const copyBadge = document.getElementById("copy-badge");
const copyBtn = document.getElementById("copy-btn");
const doneBtn = document.getElementById("done-btn");
const doneFill = document.getElementById("done-fill");
const closeBtn = document.getElementById("close-btn");
const actionBar = document.getElementById("action-bar");
const loadingArea = document.getElementById("loading-area");
const translationResult = document.getElementById("translation-result");
const correctionResult = document.getElementById("correction-result");
const popupContainer = document.querySelector(".popup-container");

const DISMISS_DELAY = 5000;
let dismissTimer = null;
let dismissStartTime = null;
let dismissRemaining = DISMISS_DELAY;

async function closePopup() {
  await invoke("close_popup");
}

function startAutoDismiss() {
  clearTimeout(dismissTimer);
  dismissStartTime = Date.now();
  doneFill.style.transition = `width ${dismissRemaining}ms linear`;
  doneFill.style.width = "0%";
  dismissTimer = setTimeout(closePopup, dismissRemaining);
}

function pauseAutoDismiss() {
  if (dismissTimer) {
    clearTimeout(dismissTimer);
    const elapsed = Date.now() - dismissStartTime;
    dismissRemaining = Math.max(0, dismissRemaining - elapsed);
    doneFill.style.transition = "none";
    const pct = (dismissRemaining / DISMISS_DELAY) * 100;
    doneFill.style.width = pct + "%";
  }
}

function resumeAutoDismiss() {
  if (dismissRemaining > 0) {
    startAutoDismiss();
  }
}

function parseCorrectionResult(text) {
  try {
    const json = JSON.parse(text);
    return {
      score: json.score ?? 5,
      suggestion: json.score === 0 ? "Hmm, that doesn't look like English!" : (json.suggestion || "Good enough!"),
      explanation: json.score === 0 ? "-" : (json.explanation || "-"),
    };
  } catch {
    return { score: 5, suggestion: "-", explanation: "-" };
  }
}

function showCorrectionResult(parsed) {
  loadingArea.style.display = "none";
  correctionResult.style.display = "block";

  const fill = correctionResult.querySelector(".score-fill");
  const pct = (parsed.score / 10) * 100;
  fill.style.width = pct + "%";
  if (parsed.score <= 3) fill.className = "score-fill score-low";
  else if (parsed.score <= 6) fill.className = "score-fill score-mid";
  else fill.className = "score-fill score-high";

  correctionResult.querySelector(".score-value").textContent =
    parsed.score + "/10";
  correctionResult.querySelector(".suggestion-text").textContent =
    parsed.suggestion;
  correctionResult.querySelector(".explanation-text").textContent =
    parsed.explanation;
}

function showTranslationResult(text) {
  loadingArea.style.display = "none";
  translationResult.style.display = "block";
  translationResult.querySelector(".result-text").textContent = text;
}

function beginAutoDismiss() {
  dismissRemaining = DISMISS_DELAY;
  doneFill.style.width = "100%";
  doneFill.offsetWidth; // force reflow
  startAutoDismiss();
}

function showError(err) {
  loadingArea.style.display = "none";
  translationResult.style.display = "block";
  const resultText = translationResult.querySelector(".result-text");
  resultText.textContent =
    typeof err === "string" ? err : err.message || "오류가 발생했습니다.";
  translationResult.classList.add("error");
  statusText.textContent = "오류";

  if (typeof err === "string" && err.includes("API 키")) {
    statusText.textContent = "설정에서 API 키를 입력해주세요";
  }

  showActionBar(false);
  beginAutoDismiss();
}

function showActionBar(showCopy) {
  actionBar.style.display = "flex";
  copyBtn.style.display = showCopy ? "block" : "none";
  if (!showCopy) {
    doneBtn.style.flex = "1";
  }
}

let copyTarget = "";

async function run() {
  let isKorean = false;
  let firstChunkReceived = false;

  try {
    const selectedText = await invoke("get_captured_text");

    isKorean = /[\uAC00-\uD7AF]/.test(selectedText);
    modeLabel.textContent = isKorean ? "Translate" : "Review";
    statusText.textContent = "처리 중...";

    let correctionBuffer = "";

    const unlistenChunk = await listen("translate-chunk", (event) => {
      const chunk = event.payload;

      if (isKorean) {
        if (!firstChunkReceived) {
          firstChunkReceived = true;
          loadingArea.style.display = "none";
          translationResult.style.display = "block";
          translationResult.querySelector(".result-text").textContent = "";
          statusText.textContent = "번역 중...";
        }
        translationResult.querySelector(".result-text").textContent += chunk;
      } else {
        correctionBuffer += chunk;
        if (!firstChunkReceived) {
          firstChunkReceived = true;
          statusText.textContent = "분석 중...";
        }
      }
    });

    const unlistenDone = await listen("translate-done", async (event) => {
      const fullText = event.payload;

      if (isKorean) {
        copyTarget = fullText;
        statusText.textContent = "완료";
        showActionBar(true);
      } else {
        const parsed = parseCorrectionResult(fullText);
        showCorrectionResult(parsed);
        statusText.textContent = "완료";

        if (parsed.score === 0 || parsed.score === 10) {
          showActionBar(false);
        } else {
          copyTarget = parsed.suggestion;
          showActionBar(true);
        }
      }

      beginAutoDismiss();

      unlistenChunk();
      unlistenDone();
      unlistenError();
    });

    const unlistenError = await listen("translate-error", (event) => {
      showError(event.payload);

      unlistenChunk();
      unlistenDone();
      unlistenError();
    });

    await invoke("start_translate", { text: selectedText });
  } catch (err) {
    showError(err);
  }
}

// Copy button
copyBtn.addEventListener("click", async () => {
  if (!copyTarget) return;
  await invoke("copy_to_clipboard", { text: copyTarget });
  copyBadge.classList.add("show");
  setTimeout(() => copyBadge.classList.remove("show"), 2000);
});

// Done button - close immediately
doneBtn.addEventListener("click", closePopup);

// Close button (x)
closeBtn.addEventListener("click", closePopup);

// Hover: pause/resume auto-dismiss
popupContainer.addEventListener("mouseenter", pauseAutoDismiss);
popupContainer.addEventListener("mouseleave", resumeAutoDismiss);

window.addEventListener("DOMContentLoaded", run);
