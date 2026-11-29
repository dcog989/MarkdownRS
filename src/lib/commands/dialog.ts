import { translate } from "$lib/i18n";
import { callBackend } from "$lib/utils/backend";

export interface DialogFilter {
  name: string;
  extensions: string[];
}

/**
 * Open a file picker parented to the app window.
 *
 * The dialog plugin's `open` does not parent the window on Linux, so the
 * portal dialog is titled after the portal process.
 */
export async function openDialog(options: { filters?: DialogFilter[] } = {}): Promise<string | null> {
  return callBackend(
    "open_dialog",
    { title: translate("command.openFile"), filters: options.filters },
    "File:OpenDialog",
    undefined,
    { ignore: true },
  );
}
