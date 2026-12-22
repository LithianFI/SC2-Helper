// The system's folder picker, for the folder lists in Settings.
import { open } from "@tauri-apps/plugin-dialog";

/** The chosen folder, or null when the picker was closed. */
export async function pickFolder(title: string): Promise<string | null> {
  const picked = await open({ directory: true, title });
  return typeof picked === "string" ? picked : null;
}
