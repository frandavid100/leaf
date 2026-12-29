// Copies the installation commands and confirms it on the button.
document.addEventListener("click", async (event) => {
  const button = event.target.closest("#copy");
  if (!button) return;
  const commands = document.getElementById("commands");
  try {
    await navigator.clipboard.writeText(commands.textContent);
    const label = button.textContent;
    if (label === button.dataset.done) return;
    button.textContent = button.dataset.done;
    setTimeout(() => { button.textContent = label; }, 1800);
  } catch {
    getSelection().selectAllChildren(commands);
  }
});

// On Windows, the button downloads the Microsoft Store installer. That installer runs
// only on Windows, so everywhere else the button keeps leading to the Store page.
const store = document.getElementById("windows");
if (store && /Windows NT 1\d/.test(navigator.userAgent)) store.href = store.dataset.installer;
