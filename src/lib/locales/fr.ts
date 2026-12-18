// French. Each part covers some of the interface; together they map every
// English string to French.
import app from "./fr/app";
import dialogs from "./fr/dialogs";
import lib from "./fr/lib";
import panels from "./fr/panels";
import shell from "./fr/shell";

export const fr: Record<string, string> = { ...app, ...shell, ...dialogs, ...panels, ...lib };
