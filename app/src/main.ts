// Base styles first, so component styles override them.
import "./app.css";
import { mount } from "svelte";
import App from "./App.svelte";

// WebKitGTK counts a mouse click on a button as keyboard focus, so `:focus-visible` alone shows rings
// on clicks. Track the last kind of input and let app.css hide rings that came from the pointer.
// Only Tab switches back: keyboard navigation starts with it, while other keys (a screenshot key,
// typing in a field) shouldn't put a ring on the button last clicked.
const root = document.documentElement;
document.addEventListener("pointerdown", () => root.toggleAttribute("data-pointer", true), true);
document.addEventListener(
  "keydown",
  (event) => {
    if (event.key === "Tab") root.toggleAttribute("data-pointer", false);
  },
  true,
);

const target = document.getElementById("app");
if (!target) throw new Error("index.html is missing #app");

export default mount(App, { target });
