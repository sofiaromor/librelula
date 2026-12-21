import { createElement } from "react";

export default function ProfileLink({ profileId, username, children, className = "", onOpenProfile, clubId = null }) {
  if (typeof profileId !== "string" || !/^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i.test(profileId)) {
    return createElement("span", { className }, children);
  }
  return createElement("a", {
    className: `reader-profile-link ${className}`.trim(),
    href: `?profile=${encodeURIComponent(profileId)}`,
    "aria-label": `Abrir el perfil de ${username || "esta persona"}`,
    onClick(event) {
      event.stopPropagation();
      if (event.button !== 0 || event.ctrlKey || event.metaKey || event.shiftKey || event.altKey || !onOpenProfile) return;
      event.preventDefault();
      onOpenProfile(profileId, clubId);
    },
  }, children);
}
