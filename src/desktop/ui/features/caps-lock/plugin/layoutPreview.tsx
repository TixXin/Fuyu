import { registerCollapsedPreviewGlyph } from "../../plugin-kernel/layoutPreviewRegistry";
import { CapsLockIcon } from "../CapsLockIcon";

registerCollapsedPreviewGlyph("caps-lock", (id) => (id === "caps-lock" ? <CapsLockIcon on size={13} /> : null));
