const exampleSelect = document.getElementById("example-select");
const exampleSummary = document.getElementById("example-summary");
const groundToggle = document.getElementById("ground-toggle");
const runBtn = document.getElementById("run-btn");
const sourceInput = document.getElementById("source-input");
const inspectorPane = document.getElementById("inspector-pane");
const runStatus = document.getElementById("run-status");

const moodValue = document.getElementById("mood-value");
const patienceFill = document.getElementById("patience-fill");
const patienceValue = document.getElementById("patience-value");
const choresValue = document.getElementById("chores-value");
const repeatsValue = document.getElementById("repeats-value");

const outputCount = document.getElementById("output-count");
const diagnosticBox = document.getElementById("diagnostic-box");
const diagnosticText = document.getElementById("diagnostic-text");
const stdoutBox = document.getElementById("stdout-box");
const stdoutEmpty = document.getElementById("stdout-empty");

const floorCount = document.getElementById("floor-count");
const floorWrap = document.getElementById("floor-wrap");
const floorBody = document.getElementById("floor-body");
const floorEmpty = document.getElementById("floor-empty");

const backtalkCount = document.getElementById("backtalk-count");
const backtalkList = document.getElementById("backtalk-list");
const backtalkEmpty = document.getElementById("backtalk-empty");

const MOOD_LABELS = {
  "unbothered": "Unbothered",
  "eye-rolling": "Eye-rolling",
  "salty": "Salty",
  "full-meltdown": "Full meltdown",
  "locked-door": "Locked door",
};

const STATE_LABELS = {
  "on_the_floor": "On the floor",
  "forced": "Forced",
  "crammed_at_curfew": "Crammed at 11:59 PM",
  "ghosted": "Ghosted",
};

let examples = [];

function sentenceMood(raw) {
  return MOOD_LABELS[raw] || raw;
}

function sentenceState(raw) {
  return STATE_LABELS[raw] || raw;
}

function plural(count, singular, pluralWord) {
  return `${count} ${count === 1 ? singular : pluralWord}`;
}

function renderOutcome(payload) {
  const { ok, report, diagnostic } = payload;

  moodValue.textContent = sentenceMood(report.mood);
  const clamped = Math.max(0, Math.min(100, report.patience));
  patienceFill.style.width = `${clamped}%`;
  patienceValue.textContent = `${report.patience} / 100`;
  choresValue.textContent = `${report.chores_completed} finished · ${report.chores_ghosted} ghosted`;
  repeatsValue.textContent = String(report.repeat_answers);

  if (diagnostic) {
    diagnosticBox.hidden = false;
    diagnosticText.textContent = diagnostic;
  } else {
    diagnosticBox.hidden = true;
    diagnosticText.textContent = "";
  }

  outputCount.textContent = plural(report.stdout.length, "line", "lines");
  if (report.stdout.length > 0) {
    stdoutBox.hidden = false;
    stdoutEmpty.hidden = true;
    stdoutBox.textContent = report.stdout.join("\n");
  } else {
    stdoutBox.hidden = true;
    stdoutBox.textContent = "";
    stdoutEmpty.hidden = Boolean(diagnostic);
  }

  floorCount.textContent = plural(report.floor.length, "item", "items");
  floorBody.replaceChildren();
  if (report.floor.length > 0) {
    floorWrap.hidden = false;
    floorEmpty.hidden = true;
    for (const item of report.floor) {
      const tr = document.createElement("tr");

      const tdLine = document.createElement("td");
      tdLine.className = "num";
      tdLine.textContent = String(item.line);

      const tdLabel = document.createElement("td");
      const code = document.createElement("code");
      code.className = "chore-symbol";
      code.textContent = item.label;
      tdLabel.appendChild(code);

      const tdState = document.createElement("td");
      tdState.textContent = sentenceState(item.state);

      const tdExcuse = document.createElement("td");
      tdExcuse.textContent = item.excuse;

      tr.append(tdLine, tdLabel, tdState, tdExcuse);
      floorBody.appendChild(tr);
    }
  } else {
    floorWrap.hidden = true;
    floorEmpty.hidden = false;
  }

  backtalkCount.textContent = plural(report.backtalk.length, "remark", "remarks");
  backtalkList.replaceChildren();
  if (report.backtalk.length > 0) {
    backtalkList.hidden = false;
    backtalkEmpty.hidden = true;
    for (const entry of report.backtalk) {
      const li = document.createElement("li");
      li.className = "backtalk-item";

      const step = document.createElement("span");
      step.className = "backtalk-step";
      step.textContent = `#${entry.step}`;

      const pat = document.createElement("span");
      pat.className = "backtalk-patience";
      pat.textContent = `${entry.patience}/100`;

      const msg = document.createElement("span");
      msg.className = "backtalk-msg";
      msg.textContent = entry.message;

      li.append(step, pat, msg);
      backtalkList.appendChild(li);
    }
  } else {
    backtalkList.hidden = true;
    backtalkEmpty.hidden = false;
  }

  runStatus.textContent = ok ? "Finished at curfew" : "Stopped with attitude";
}

async function runCurrentSource() {
  runBtn.disabled = true;
  inspectorPane.setAttribute("aria-busy", "true");
  runStatus.textContent = "Running interpreter…";

  try {
    const res = await fetch("/api/run", {
      method: "POST",
      headers: { "content-type": "application/json" },
      body: JSON.stringify({
        source: sourceInput.value,
        grounded: groundToggle.checked,
      }),
    });

    if (!res.ok) {
      throw new Error(`HTTP ${res.status}`);
    }
    const payload = await res.json();
    renderOutcome(payload);
  } catch (err) {
    diagnosticBox.hidden = false;
    diagnosticText.textContent = `Could not reach local Teenager server (${err instanceof Error ? err.message : "request failed"}).`;
    stdoutBox.hidden = true;
    stdoutEmpty.hidden = true;
    runStatus.textContent = "Connection error";
  } finally {
    runBtn.disabled = false;
    inspectorPane.removeAttribute("aria-busy");
  }
}

async function boot() {
  try {
    const res = await fetch("/api/examples");
    if (!res.ok) {
      throw new Error(`HTTP ${res.status}`);
    }
    examples = await res.json();
    exampleSelect.replaceChildren();
    for (const ex of examples) {
      const opt = document.createElement("option");
      opt.value = ex.slug;
      opt.textContent = ex.title;
      exampleSelect.appendChild(opt);
    }
    if (examples.length > 0) {
      sourceInput.value = examples[0].source;
      exampleSummary.textContent = examples[0].summary;
      await runCurrentSource();
    }
  } catch (err) {
    runStatus.textContent = "Failed to load examples";
    diagnosticBox.hidden = false;
    diagnosticText.textContent = `Failed to load examples: ${err instanceof Error ? err.message : "unknown error"}`;
  }
}

exampleSelect.addEventListener("change", () => {
  const chosen = examples.find((item) => item.slug === exampleSelect.value);
  if (chosen) {
    sourceInput.value = chosen.source;
    exampleSummary.textContent = chosen.summary;
    runCurrentSource();
  }
});

groundToggle.addEventListener("change", () => {
  runCurrentSource();
});

runBtn.addEventListener("click", () => {
  runCurrentSource();
});

sourceInput.addEventListener("keydown", (event) => {
  if ((event.ctrlKey || event.metaKey) && event.key === "Enter") {
    event.preventDefault();
    runCurrentSource();
  }
});

boot();
