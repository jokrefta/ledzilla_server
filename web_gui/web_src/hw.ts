import { apiCall } from "./api.js";
import { log } from "./log.js";

const textBox = document.getElementById("hw-params") as HTMLTextAreaElement;
const getBtn = document.getElementById("btn-get-hw") as HTMLButtonElement;
const postBtn = document.getElementById("btn-post-hw") as HTMLButtonElement;

getBtn.addEventListener("click", async () => {
  try {
    const params = await apiCall("GET", "/hw-params");
    textBox.value = JSON.stringify(params, null, 2);
  } catch {
    // apiCall has already logged the error. Keep any existing edits.
  }
});

postBtn.addEventListener("click", async () => {
  // Parse first, so a typo is reported here without contacting the server.
  let params: unknown;
  try {
    params = JSON.parse(textBox.value);
  } catch (err) {
    log(`Not sent, invalid JSON: ${(err as Error).message}`, "err");
    return;
  }
  if (typeof params !== "object" || params === null || Array.isArray(params)) {
    log("Not sent, the config must be a JSON object", "err");
    return;
  }

  try {
    await apiCall("POST", "/hw-params", params);
  } catch {
    // Already logged by apiCall.
  }
});
