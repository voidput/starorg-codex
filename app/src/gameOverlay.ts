// The game overlay's page (docs/plans/specs/game-overlay.md): the sixth Vite entry, one of the
// player's overlay designs over the running game, in a transparent window of the app that takes no
// click and no key. It loads none of the main window's screens and no sound code. It hears the app's
// events and calls two commands: "I listen" and, with a team part, the teammates.
import './fonts.css';
import './panelOverlay.css';
import { mount } from 'svelte';
import GameOverlayApp from './GameOverlayApp.svelte';

const target = document.getElementById('game-overlay');
if (!target) throw new Error('#game-overlay missing from game-overlay.html');
export default mount(GameOverlayApp, { target });
