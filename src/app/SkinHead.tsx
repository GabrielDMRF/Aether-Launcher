import { UserRound } from "lucide-react";

export function SkinHead({
  skinUrl,
  alt,
}: {
  skinUrl: string | null;
  alt: string;
}) {
  if (!skinUrl) return <UserRound size={18} aria-hidden="true" />;

  return (
    <span className="skin-head" role="img" aria-label={alt}>
      <span className="skin-head-face" style={{ backgroundImage: `url("${skinUrl}")` }} />
      <span className="skin-head-overlay" style={{ backgroundImage: `url("${skinUrl}")` }} />
    </span>
  );
}
