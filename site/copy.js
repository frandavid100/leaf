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
