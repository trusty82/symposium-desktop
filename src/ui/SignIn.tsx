import { invoke } from '@tauri-apps/api/core';
import { useEffect, useState } from 'react';
import type { Ctx } from '../App';
import type { Me } from '../types';
import Pairing from './Pairing';

/**
 * La page d'accueil de l'application, à chaque ouverture : se connecter avec Battle.net (par le site
 * de la guilde) ; déjà connecté, « Continuer » en tant que soi, ou changer de compte. La session reste
 * gardée : les envois en arrière-plan continuent, fenêtre fermée.
 */
export default function SignIn({ ctx, onContinue }: { ctx: Ctx; onContinue: () => void }) {
    const token = ctx.settings?.token ?? '';
    const [me, setMe] = useState<Me | null>(null);
    const [checking, setChecking] = useState(Boolean(token));

    useEffect(() => {
        if (!token) {
            setMe(null);
            setChecking(false);
            return;
        }
        setChecking(true);
        invoke<Me>('test_connection', { token })
            .then(setMe)
            .catch(() => setMe(null))
            .finally(() => setChecking(false));
    }, [token]);

    return (
        <div className="signin">
            <section className="signin-pitch">
                <p className="brand">
                    <span className="brand-mark" aria-hidden="true">
                        S
                    </span>
                    Symposium
                </p>
                <h1>Ton compagnon de guilde, à côté du jeu</h1>
                <ul className="checks">
                    <li>Ta fiche arrive sur le site quand tu quittes le jeu.</li>
                    <li>Chaque boss est envoyé et analysé, wipes compris.</li>
                    <li>L’addon reste à jour tout seul.</li>
                </ul>
                <p className="dim small signin-version">Version {ctx.version}</p>
            </section>

            <section className="signin-form" aria-labelledby="signin-title">
                {token ? (
                    <>
                        <h2 id="signin-title">Bon retour</h2>
                        <div className="identity" aria-live="polite">
                            <span className="identity-avatar" aria-hidden="true">
                                {(me?.name ?? '?').charAt(0).toUpperCase()}
                            </span>
                            <span className="identity-text">
                                <span className="strong">{checking ? 'Vérification…' : (me?.name ?? 'Compte relié')}</span>
                                <span className="dim small">
                                    {checking ? 'auprès du site de la guilde' : me ? (me.member ? 'Membre de Symposium' : 'Compte du site') : 'Site injoignable : tu peux continuer quand même.'}
                                </span>
                            </span>
                        </div>
                        <div className="signin-action">
                            <button type="button" className="btn primary" onClick={onContinue} disabled={checking}>
                                Continuer
                            </button>
                        </div>
                        <button type="button" className="link" onClick={() => void ctx.signOut()}>
                            Changer de compte
                        </button>
                    </>
                ) : (
                    <>
                        <h2 id="signin-title">Se connecter</h2>
                        <p className="dim">Avec le compte Battle.net de ton personnage : c’est celui qui te connecte au site de la guilde.</p>
                        <div className="signin-action">
                            <Pairing ctx={ctx} />
                        </div>
                        <p className="small">
                            Pas encore dans la guilde ?{' '}
                            <button type="button" className="link" onClick={() => ctx.open(`${ctx.site}/nous-rejoindre`)}>
                                Candidater
                            </button>
                        </p>
                    </>
                )}
            </section>
        </div>
    );
}
