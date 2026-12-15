import { defineSlot } from "../../plugin-kernel/slots";
import { MessageBanner } from "../banner/MessageBanner";
import { messagesIsland } from "./islandState";
import { OWNER } from "./owner.ts";

const overlaySlot = defineSlot<object>("island.overlay/v1");

function BannerOverlay() {
  const banner = messagesIsland.use()?.banner;
  return banner ? <MessageBanner key={banner.instance} {...banner} /> : null;
}

overlaySlot.add({ id: "messages.banner", component: BannerOverlay }, OWNER);
