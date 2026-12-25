/** Long enough to look at the picture before its message, as in the app. */
const TURN_AFTER = 4200;

/** The envelope opens with a click, the card turns over, and the album picks another. */
export function initPostcards(root: HTMLElement) {
  const mail = root.querySelector<HTMLElement>("[data-mail]");
  const post = mail?.querySelector<HTMLElement>("[data-mail-post]");
  if (!mail || !post || mail.dataset.ready) return;
  mail.dataset.ready = "true";

  const hint = mail.querySelector<HTMLElement>("[data-mail-hint]");
  const picks = [...mail.querySelectorAll<HTMLElement>("[data-mail-pick]")];
  let turning = 0;

  const describe = () => {
    const title = mail.querySelector("[data-mail-title]")?.textContent ?? "";
    const message = mail.querySelector("[data-mail-message]")?.textContent ?? "";
    const open = post.dataset.open !== undefined;
    post.setAttribute("aria-label", open ? `Postcard from ${title}: ${message} Turn it over` : "Open the envelope");
    if (hint) hint.textContent = open ? "Turn over" : "Open me";
  };

  const turn = (back?: boolean) => {
    window.clearTimeout(turning);
    post.toggleAttribute("data-back", back);
  };

  const open = () => {
    if (post.dataset.open === undefined) {
      post.dataset.open = "";
      turning = window.setTimeout(() => turn(true), TURN_AFTER);
    } else {
      turn();
    }
    describe();
  };

  const pick = (button: HTMLElement) => {
    const { title = "", message = "", note = "", picture = "", sprite = "" } = button.dataset;
    const write = (name: string, text: string) => {
      const node = mail.querySelector(`[data-mail-${name}]`);
      if (node) node.textContent = text;
    };
    write("title", title);
    write("message", message);
    write("note", note);
    mail.querySelectorAll<HTMLElement>("[data-mail-scene], [data-mail-sky]").forEach((node) => {
      node.style.backgroundImage = `url(${picture})`;
    });
    mail.querySelectorAll<HTMLElement>("[data-mail-mascot]").forEach((node) => {
      node.style.cssText = sprite;
    });
    picks.forEach((other) => other.setAttribute("aria-pressed", String(other === button)));
    turn(false);
    if (post.dataset.open === undefined) open();
    else turning = window.setTimeout(() => turn(true), TURN_AFTER / 2);
    describe();
  };

  post.addEventListener("click", open);
  picks.forEach((button) => button.addEventListener("click", () => pick(button)));
}
