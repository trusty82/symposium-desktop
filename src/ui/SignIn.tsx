import type { Ctx } from '../App';
import Pairing from './Pairing';

/** Premier lancement, ou accès perdu : se connecter avec Battle.net, par le site de la guilde. */
export default function SignIn({ ctx }: { ctx: Ctx }) {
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
            </section>
        </div>
    );
}
