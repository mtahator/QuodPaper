// The paper view for other hosts (P1.M7.BRG.3): the Lab embeds the Reader's view of a paper as it
// is, with a slot for the method panel. The slot is hidden unless the host shows it (Reader 1.0
// never does; the Lab fills it in Phase 2, UND.H).

import type { Paper } from "@electropaper/bindings";
import { t } from "@electropaper/kit";
import { type JSX, Show } from "solid-js";

import { type Marks, Viewer, type ViewerApi, type ViewerStatus } from "../viewer/Viewer";

export interface PaperViewProps {
  paper: Paper;
  /** Whether keys and the selection bar act on this view (default true). */
  active?: boolean;
  /** Search hits to mark. */
  marks?: Marks;
  onReady?: (api: ViewerApi) => void;
  onStatus?: (s: ViewerStatus) => void;
  /** The method panel, from the host. */
  methodPanel?: JSX.Element;
  /** Show the method panel (hidden by default). */
  showMethodPanel?: boolean;
}

export function PaperView(props: PaperViewProps): JSX.Element {
  return (
    <div class="paper-view" classList={{ "with-method": !!props.showMethodPanel && !!props.methodPanel }}>
      <Viewer
        paper={props.paper}
        active={props.active ?? true}
        marks={props.marks ?? { hits: [], active: null }}
        onReady={(api) => props.onReady?.(api)}
        onStatus={(s) => props.onStatus?.(s)}
      />
      <Show when={props.showMethodPanel && props.methodPanel}>
        <aside class="method-panel" aria-label={t("method_panel.title")}>
          {props.methodPanel}
        </aside>
      </Show>
    </div>
  );
}
