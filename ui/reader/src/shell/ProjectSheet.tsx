// Add papers to a project (P1.M7.BRG.1): choose the project's folder and tags; the papers are copied
// there with their details and tags, and the library stays open.

import { Button, Dialog, showToast, t } from "@electropaper/kit";
import { type JSX, Show, createSignal } from "solid-js";

import { bus, pickFolder } from "../host";

export function ProjectSheet(props: { papers: string[]; onClose: () => void; onError: (e: unknown) => void }): JSX.Element {
  const [folder, setFolder] = createSignal<string | null>(null);
  const [tags, setTags] = createSignal("");
  const [busy, setBusy] = createSignal(false);
  const choose = (): void => void pickFolder(t("project_add.choose")).then((f) => f && setFolder(f)).catch(props.onError);
  const add = async (): Promise<void> => {
    const f = folder();
    if (!f) return;
    setBusy(true);
    try {
      const list = tags().split(",").map((x) => x.trim()).filter(Boolean);
      const r = await bus("workspace.add_to_project", { folder: f, papers: props.papers, tags: list });
      showToast(t("project_add.done", { n: r.added, project: r.project }));
      props.onClose();
    } catch (e) {
      props.onError(e);
    } finally {
      setBusy(false);
    }
  };
  return (
    <Dialog
      title={t("project_add.title", { n: props.papers.length })}
      onCancel={props.onClose}
      actions={
        <>
          <Button onClick={props.onClose}>{t("common.cancel")}</Button>
          <Button variant="primary" disabled={!folder() || busy()} onClick={() => void add()}>
            {t("project_add.add")}
          </Button>
        </>
      }
    >
      <div class="project-sheet">
        <p class="muted">{t("project_add.about")}</p>
        <div class="row">
          <Button icon="folder" onClick={choose}>
            {t("project_add.choose")}
          </Button>
          <Show when={folder()}>
            <span class="small">{folder()}</span>
          </Show>
        </div>
        <label class="field">
          <span>{t("project_add.tags")}</span>
          <input class="ep-input" value={tags()} placeholder={t("project_add.tags_hint")} onInput={(e) => setTags(e.currentTarget.value)} />
        </label>
      </div>
    </Dialog>
  );
}
