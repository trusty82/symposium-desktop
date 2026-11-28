import { useEffect, useLayoutEffect, useRef, useState } from 'react';

export interface TourStep {
    /** L'élément à éclairer : [data-tour="…"]. */
    target: string;
    title: string;
    text: string;
}

const KEY = 'symposium.tours';

/** Les visites déjà vues (par page), gardées dans l'application. */
export function seenTours(): string[] {
    try {
        return JSON.parse(localStorage.getItem(KEY) ?? '[]');
    } catch {
        return [];
    }
}

export function markTour(name: string) {
    try {
        localStorage.setItem(KEY, JSON.stringify([...new Set([...seenTours(), name])]));
    } catch {
        // Stockage indisponible : la visite reviendra, sans gravité.
    }
}

export function resetTours() {
    try {
        localStorage.removeItem(KEY);
    } catch {
        // idem
    }
}

/**
 * Visite guidée : l'écran s'assombrit, l'élément expliqué reste éclairé, une bulle donne le titre,
 * une phrase, « 1 / 3 », Précédent / Suivant / Terminer. Échap ou la croix la ferment.
 */
export default function Tour({ steps, onClose }: { steps: TourStep[]; onClose: () => void }) {
    const [i, setI] = useState(0);
    const [rect, setRect] = useState<DOMRect | null>(null);
    const next = useRef<HTMLButtonElement>(null);
    const step = steps[i];

    useLayoutEffect(() => {
        const el = document.querySelector<HTMLElement>(`[data-tour="${step.target}"]`);
        el?.scrollIntoView({ block: 'nearest' });
        const measure = () => setRect(el ? el.getBoundingClientRect() : null);
        measure();
        window.addEventListener('resize', measure);
        return () => window.removeEventListener('resize', measure);
    }, [step.target]);

    useEffect(() => {
        next.current?.focus();
        const onKey = (e: KeyboardEvent) => e.key === 'Escape' && onClose();
        window.addEventListener('keydown', onKey);
        return () => window.removeEventListener('keydown', onKey);
    }, [i, onClose]);

    const pad = 6;
    const spot = rect ? { left: rect.left - pad, top: rect.top - pad, width: rect.width + pad * 2, height: rect.height + pad * 2 } : null;
    // La bulle à droite de l'élément, sinon dessous, sinon au centre.
    const width = 300;
    const tip = spot
        ? spot.left + spot.width + 16 + width < window.innerWidth
            ? { left: spot.left + spot.width + 16, top: Math.max(16, Math.min(spot.top, window.innerHeight - 200)) }
            : { left: Math.max(16, Math.min(spot.left, window.innerWidth - width - 16)), top: Math.min(spot.top + spot.height + 16, window.innerHeight - 200) }
        : { left: (window.innerWidth - width) / 2, top: window.innerHeight / 3 };

    return (
        <div className="tour" role="dialog" aria-modal="true" aria-labelledby="tour-title">
            {spot ? <div className="tour-spot" style={spot} /> : <div className="tour-dim" />}
            <div className="tour-tip" style={{ ...tip, width }}>
                <div className="tour-head">
                    <h2 id="tour-title">{step.title}</h2>
                    <button type="button" className="icon-btn" aria-label="Fermer la visite" onClick={onClose}>
                        ✕
                    </button>
                </div>
                <p>{step.text}</p>
                <div className="tour-foot">
                    <span className="dim small">
                        {i + 1} / {steps.length}
                    </span>
                    <span className="tour-actions">
                        <button type="button" className="btn ghost small-btn" onClick={() => setI(Math.max(0, i - 1))} disabled={i === 0}>
                            Précédent
                        </button>
                        <button
                            ref={next}
                            type="button"
                            className="btn light small-btn"
                            onClick={() => (i === steps.length - 1 ? onClose() : setI(i + 1))}
                        >
                            {i === steps.length - 1 ? 'Terminer' : 'Suivant'}
                        </button>
                    </span>
                </div>
            </div>
        </div>
    );
}
