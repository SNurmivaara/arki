import { mount } from "svelte";
import "./app.css";
import App from "./App.svelte";
import { keepUpToDate } from "./lib/updates";

mount(App, { target: document.getElementById("app")! });
keepUpToDate();
