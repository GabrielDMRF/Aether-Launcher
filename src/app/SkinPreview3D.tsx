import { useEffect, useRef, useState } from "react";
import { IdleAnimation, SkinViewer } from "skinview3d";

export function SkinPreview3D({
  skinUrl,
  capeUrl,
  model,
}: {
  skinUrl: string | null;
  capeUrl: string | null;
  model: "classic" | "slim" | null;
}) {
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const viewerRef = useRef<SkinViewer | null>(null);
  const [previewError, setPreviewError] = useState<string | null>(null);

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;

    let viewer: SkinViewer;
    try {
      viewer = new SkinViewer({
        canvas,
        width: 420,
        height: 460,
        pixelRatio: "match-device",
      });
    } catch {
      setPreviewError("La vista 3D no está disponible en este dispositivo.");
      return;
    }

    viewer.autoRotate = true;
    viewer.autoRotateSpeed = 0.3;
    viewer.animation = new IdleAnimation();
    viewer.zoom = 0.78;
    viewer.controls.enablePan = false;
    viewer.controls.enableZoom = false;
    viewerRef.current = viewer;

    const container = canvas.parentElement;
    const resizeObserver = new ResizeObserver(() => {
      if (!container) return;
      const { width, height } = container.getBoundingClientRect();
      if (width > 0 && height > 0) viewer.setSize(Math.round(width), Math.round(height));
    });
    if (container) resizeObserver.observe(container);

    return () => {
      resizeObserver.disconnect();
      viewer.dispose();
      viewerRef.current = null;
    };
  }, []);

  useEffect(() => {
    const viewer = viewerRef.current;
    if (!viewer) return;
    viewer.playerObject.cape.visible = Boolean(capeUrl);
  }, [capeUrl]);

  useEffect(() => {
    const viewer = viewerRef.current;
    if (!viewer) return;
    let mounted = true;
    setPreviewError(null);
    if (!skinUrl) {
      viewer.resetSkin();
      return () => {
        mounted = false;
      };
    }

    const skinModel = model === "slim" ? "slim" : model === "classic" ? "default" : "auto-detect";
    void viewer.loadSkin(skinUrl, { model: skinModel }).catch(() => {
      if (mounted) {
        viewer.resetSkin();
        setPreviewError("No se pudo cargar la skin actual del perfil.");
      }
    });
    return () => {
      mounted = false;
    };
  }, [model, skinUrl]);

  useEffect(() => {
    const viewer = viewerRef.current;
    if (!viewer) return;
    let mounted = true;
    if (!capeUrl) {
      viewer.loadCape(null);
      viewer.playerObject.cape.visible = false;
      return () => {
        mounted = false;
      };
    }
    viewer.playerObject.cape.visible = false;
    void viewer.loadCape(capeUrl, { makeVisible: true }).then(() => {
      if (mounted) viewer.playerObject.cape.visible = true;
    }).catch(() => {
      if (mounted) {
        viewer.playerObject.cape.visible = false;
        setPreviewError("No se pudo cargar la capa actual del perfil.");
      }
    });
    return () => {
      mounted = false;
    };
  }, [capeUrl]);

  return (
    <section className="profile-preview-card" aria-labelledby="profile-preview-title">
      <div className="profile-preview-heading">
        <div>
          <p className="eyebrow"><span className="eyebrow-line" /> VISTA PREVIA</p>
          <h3 id="profile-preview-title">Tu personaje</h3>
          <p>Arrastra para girar el personaje y ver la capa.</p>
        </div>
      </div>
      <div className="profile-preview-stage">
        <canvas ref={canvasRef} aria-label="Vista 3D de la skin y capa actuales" />
        {!skinUrl && <p className="profile-preview-empty">Esta cuenta aún no tiene una skin activa.</p>}
        {previewError && <p className="profile-preview-error" role="alert">{previewError}</p>}
      </div>
    </section>
  );
}
