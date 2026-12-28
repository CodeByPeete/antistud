// Does work for the page beside it: gets a packed job, says with numbers from 0 to 1 how far it is, and answers with
// the packed result.
import start, { do_job } from "web.js";

const ready = start();
onmessage = async ({ data }) => {
  await ready;
  postMessage(do_job(data, postMessage));
};
