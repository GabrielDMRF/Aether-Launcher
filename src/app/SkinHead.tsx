import { useEffect, useState } from "react";
import { UserRound } from "lucide-react";

export function SkinHead({
  skinUrl,
  alt,
}: {
  skinUrl: string | null;
  alt: string;
}) {
  const [unavailableUrl, setUnavailableUrl] = useState<string | null>(null);

  useEffect(() => {
    if (!skinUrl) return;
    let active = true;
    const image = new Image();
    image.onload = () => {
      if (active) setUnavailableUrl(null);
    };
    image.onerror = () => {
      if (active) setUnavailableUrl(skinUrl);
    };
    image.src = skinUrl;
    return () => {
      active = false;
    };
  }, [skinUrl]);

  if (!skinUrl || unavailableUrl === skinUrl) {
    return <UserRound size={18} aria-hidden="true" />;
  }

  return (
    <span className="skin-head" role="img" aria-label={alt}>
      <span className="skin-head-face" style={{ backgroundImage: `url("${skinUrl}")` }} />
      <span className="skin-head-overlay" style={{ backgroundImage: `url("${skinUrl}")` }} />
    </span>
  );
}
