// A test host (P1.M7.BRG.3): embeds <PaperView> through the package's export, with a method panel,
// as the Lab will. Type-checked with the Reader; not shipped (nothing imports it).

import type { Paper } from "@electropaper/bindings";
import type { JSX } from "solid-js";

import { PaperView, type ViewerApi } from "@electropaper/reader-ui/embed";

export function TestHost(props: { paper: Paper; onApi: (api: ViewerApi) => void }): JSX.Element {
  return <PaperView paper={props.paper} onReady={props.onApi} showMethodPanel methodPanel={<p>Method graph</p>} />;
}
