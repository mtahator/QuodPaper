// What to expect of a small model, said where a model is chosen (the first-run setup and Settings)
// and nowhere else: answers carry no warning (docs/design/first-run-setup.md, *Small models*).

import { Icon, t } from "@quodpaper/kit";
import type { JSX } from "solid-js";

export function LocalWarning(): JSX.Element {
  return (
    <p class="local-warning">
      <Icon name="circle-alert" size={14} />
      <span>{t("setup.ai.local_warning")}</span>
    </p>
  );
}
