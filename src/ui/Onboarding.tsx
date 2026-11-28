import { useState } from 'react';
import type { Ctx } from '../App';
import { FLAVORS } from '../types';
import { versionLabel } from '../version';

const STEPS = ['Connexion', 'Le jeu', 'L’addon', 'Les combats', 'Prêt'];

/**
 * Premier lancement, après la connexion : une étape à la fois — le jeu (dossier de WoW), l'addon,
 * l'envoi des combats — puis la visite guidée. Chaque étape se fait ou se passe ; tout se retrouve ensuite.
 */
export default function Onboarding({ ctx, onDone }: { ctx: Ctx; onDone: (tour: boolean) => void }) {
    const [step, setStep] = useState(1);
    const [chosen, setChosen] = useState<string>(ctx.settings?.savedVariables || ctx.candidates[0]?.path || '');
    const [combat, setCombat] = useState(ctx.settings?.uploadCombatLogs ?? true);
    const [saving, setSaving] = useState(false);
    const addon = ctx.addon;
    const installed = Boolean(addon?.installed) && !addon?.updateAvailable;

    const next = async () => {
        if (step === 2 && chosen && chosen !== ctx.settings?.savedVariables) {
            setSaving(true);
            const ok = await ctx.save({ savedVariables: chosen });
            setSaving(false);
            if (!ok) return;
        }
        if (step === 3 && !installed) {
            setSaving(true);
            await ctx.updateAddon();
            setSaving(false);
        }
        if (step === 4 && combat !== ctx.settings?.uploadCombatLogs) {
            await ctx.save({ uploadCombatLogs: combat });
        }
        if (step === 5) return onDone(true);
        setStep(step + 1);
    };

    const label = ['Continuer', chosen ? 'Utiliser ce jeu' : 'Continuer', installed ? 'Continuer' : 'Installer l’addon', 'Continuer', 'Commencer la visite'][step - 1];

    return (
        <div className="onboarding">
            <header className="onboarding-head">
                <p className="brand">
                    <span className="brand-mark" aria-hidden="true">
                        S
                    </span>
                    Bienvenue
                </p>
                <span className="dim small">
                    Étape {step} sur {STEPS.length}
                </span>
            </header>
            <ol className="stepper" aria-label="Étapes">
                {STEPS.map((s, i) => (
                    <li key={s}>
                        <button type="button" onClick={() => setStep(i + 1)} aria-current={step === i + 1 ? 'step' : undefined}>
                            <span className={`stepper-bar${i + 1 < step ? ' done' : i + 1 === step ? ' now' : ''}`} aria-hidden="true" />
                            <span className="stepper-label">{s}</span>
                        </button>
                    </li>
                ))}
            </ol>

            <section className="onboarding-card" key={step}>
                {step === 1 && (
                    <>
                        <h1>Connecté</h1>
                        <p className="lead">Ton compte Symposium est relié à cet ordinateur. L’application va maintenant trouver le jeu.</p>
                        <p className="good strong">✓ Battle.net connecté</p>
                    </>
                )}
                {step === 2 && (
                    <>
                        <h1>Où est installé WoW ?</h1>
                        <p className="lead">Choisis la version du jeu avec laquelle tu joues dans la guilde.</p>
                        {ctx.candidates.length === 0 ? (
                            <p className="warn">Aucune installation trouvée. Lance le jeu une fois, puis réessaie.</p>
                        ) : (
                            <fieldset className="choices">
                                <legend className="sr-only">Version du jeu</legend>
                                {ctx.candidates.map((c) => (
                                    <label key={c.path} className={`choice${chosen === c.path ? ' selected' : ''}`}>
                                        <input type="radio" name="jeu" checked={chosen === c.path} onChange={() => setChosen(c.path)} />
                                        <span className="choice-text">
                                            <span className="strong">
                                                {FLAVORS[c.flavor] ?? c.flavor} · {c.account}
                                            </span>
                                            <span className="dim small path">{c.path}</span>
                                        </span>
                                        {c.flavor === '_classic_beta_' && <span className="good small strong">recommandé</span>}
                                    </label>
                                ))}
                            </fieldset>
                        )}
                        <button type="button" className="link" onClick={() => void ctx.detect()}>
                            Chercher à nouveau
                        </button>
                    </>
                )}
                {step === 3 && (
                    <>
                        <h1>Installer l’addon</h1>
                        <p className="lead">Invitations aux raids, EPGP, jets de dés et ta fiche : l’application l’installe et le garde à jour.</p>
                        <p className={installed ? 'good strong' : 'warn'}>
                            {installed
                                ? `✓ Addon ${versionLabel(addon!.installed!)} installé`
                                : addon?.installed
                                  ? `Ta version : ${versionLabel(addon.installed)}, la dernière : ${versionLabel(addon.latest ?? '')}`
                                  : 'Pas encore installé'}
                        </p>
                    </>
                )}
                {step === 4 && (
                    <>
                        <h1>Envoyer tes combats de boss ?</h1>
                        <p className="lead">
                            L’addon lance le journal de combat en raid et en donjon ; l’application envoie chaque boss à la fin, pour l’analyse des
                            wipes et le replay. Tu pourras changer d’avis dans les réglages.
                        </p>
                        <label className="check">
                            <input type="checkbox" checked={combat} onChange={(e) => setCombat(e.target.checked)} />
                            Oui, envoyer mes combats de boss
                        </label>
                    </>
                )}
                {step === 5 && (
                    <>
                        <h1>Tout est prêt</h1>
                        <p className="lead">
                            L’application travaille en arrière-plan. Lance le jeu : ta fiche partira quand tu le quitteras. Une courte visite te montre
                            où tout se trouve.
                        </p>
                    </>
                )}

                <footer className="onboarding-foot">
                    {step > 1 ? (
                        <button type="button" className="btn ghost" onClick={() => setStep(step - 1)}>
                            Étape précédente
                        </button>
                    ) : (
                        <span />
                    )}
                    <span className="onboarding-actions">
                        {step === 5 && (
                            <button type="button" className="link" onClick={() => onDone(false)}>
                                Passer la visite
                            </button>
                        )}
                        <button type="button" className="btn primary" onClick={() => void next()} disabled={saving || Boolean(ctx.busy)}>
                            {saving || ctx.busy ? 'Un instant…' : label}
                        </button>
                    </span>
                </footer>
            </section>
        </div>
    );
}
