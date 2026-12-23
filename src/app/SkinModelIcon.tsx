type SkinModel = "classic" | "slim";

export function SkinModelIcon({ model }: { model: SkinModel }) {
  const armWidth = model === "classic" ? 4 : 3;
  const leftArmX = model === "classic" ? 0 : 1;

  return (
    <svg
      className="skin-model-icon"
      width="30"
      height="60"
      viewBox="0 0 16 32"
      shapeRendering="crispEdges"
      fill="currentColor"
      role="img"
      aria-label={`Modelo ${model === "classic" ? "Classic" : "Slim"}`}
    >
      <rect x="4" y="0" width="8" height="8" />
      <rect x="5" y="3" width="2" height="2" fill="#0c0f13" />
      <rect x="9" y="3" width="2" height="2" fill="#0c0f13" />
      <rect x="4" y="8" width="8" height="12" opacity=".75" />
      <rect x={leftArmX} y="8" width={armWidth} height="12" opacity=".9" />
      <rect x="12" y="8" width={armWidth} height="12" opacity=".9" />
      <rect x="4" y="20" width="4" height="12" opacity=".55" />
      <rect x="8" y="20" width="4" height="12" opacity=".55" />
    </svg>
  );
}
