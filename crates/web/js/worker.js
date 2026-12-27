// Does work for the page beside it: gets a packed job and answers with its packed result.
import start, { do_job } from "web.js";

const ready = start();
onmessage = async ({ data }) => {
  await ready;
  postMessage(do_job(data));
};
