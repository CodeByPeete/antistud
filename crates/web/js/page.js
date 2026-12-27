// Starts the page.
import "@fontsource-variable/inter";
import "@fontsource-variable/jetbrains-mono";
import "../style/base.css";
import "../style/shell.css";
import "../style/controls.css";
import "../style/views.css";
import "../style/panels.css";
import "../style/text.css";
import "../style/overlays.css";
import "../style/dialogs.css";
import "../style/library.css";
import "../style/small.css";
import start, { start_page } from "web.js";

await start();
start_page();
