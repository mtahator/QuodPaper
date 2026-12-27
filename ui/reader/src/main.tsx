import "@quodpaper/kit/tokens.css";
import "@quodpaper/kit/kit.css";
import "./reader.css";

import { Gallery, MenuHost, ToastHost, applySettings, applyTheme, installKeymap, installTooltips } from "@quodpaper/kit";
import { render } from "solid-js/web";

import { App } from "./App";
import { drawForTheEngine } from "./intel/formula-drawing";
import { keepInterfaceSize } from "./viewer/zoom";

applyTheme();
applySettings();
installKeymap();
installTooltips();
keepInterfaceSize();
drawForTheEngine();

const root = document.getElementById("root");
// `#gallery`: the kit gallery, for reviewing every component in every theme.
const Page = location.hash === "#gallery" ? Gallery : App;
if (root)
  render(
    () => (
      <>
        <Page />
        <MenuHost />
        <ToastHost />
      </>
    ),
    root,
  );
