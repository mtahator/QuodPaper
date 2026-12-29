// A paper reached the tokens a service may use for it, and the person asked for more work on it.

import { Button, Dialog, t } from "@quodpaper/kit";
import { For, type JSX, Show, createResource } from "solid-js";

import { bus } from "../host";
import { answerLimit, type LimitQuestion, limitQuestion } from "./paper-use";
import { tokens } from "./where-models";

/** More than this are only counted. */
const NAMED = 5;

export function PaperLimitAsk(): JSX.Element {
  return (
    <Show when={limitQuestion()} keyed>
      {(q) => <Ask q={q} />}
    </Show>
  );
}

function Ask(p: { q: LimitQuestion }): JSX.Element {
  const [titles] = createResource(() => Promise.all(p.q.papers.slice(0, NAMED).map((id) => bus("workspace.get_paper", { id }).then((x) => x.title, () => ""))));
  const n = p.q.papers.length;
  return (
    <Dialog
      title={n === 1 ? t("limit.ask_one") : t("limit.ask_many", { n })}
      onCancel={() => answerLimit(p.q, false)}
      actions={
        <>
          <Button onClick={() => answerLimit(p.q, false)}>{t("limit.stop")}</Button>
          <Button variant="primary" data-autofocus onClick={() => answerLimit(p.q, true)}>
            {t("limit.go_on")}
          </Button>
        </>
      }
    >
      <div class="limit-ask">
        <ul>
          <For each={(titles() ?? []).filter(Boolean)}>{(x) => <li>{x}</li>}</For>
        </ul>
        <p>{t("limit.ask_text", { limit: tokens(p.q.limit) })}</p>
      </div>
    </Dialog>
  );
}
