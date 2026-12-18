// Atrás y adelante con los botones laterales del ratón (y las teclas «Atrás»/«Adelante» del teclado).
//
// El software del ratón puede mandar estos botones de tres formas: como botones 4 y 5 del ratón,
// como teclas «BrowserBack»/«BrowserForward» o como el comando de Windows APPCOMMAND, que la vista
// web convierte en «volver a la página anterior» sin avisar a la página. Para que funcionen todas,
// la ventana tiene tres entradas de historial y siempre está en la del medio: si algo la mueve hacia
// atrás o hacia adelante, se deshace el movimiento y se navega en el panel activo.
import { estado } from './estado';

type Direccion = 'atras' | 'adelante';

/** Hora de la última navegación hecha directamente (botón del ratón o tecla), para no repetirla. */
let ultima = 0;

function navegar(d: Direccion): void {
  const p = estado.activo;
  if (!p) return;
  ultima = performance.now();
  if (d === 'atras') p.atras();
  else p.adelante();
}

export function iniciarRaton(): void {
  // Botones 4 y 5: se cancela el ratón pulsado para que la vista web no navegue por su cuenta.
  const lateral = (e: MouseEvent): Direccion | null => (e.button === 3 ? 'atras' : e.button === 4 ? 'adelante' : null);
  window.addEventListener('mousedown', (e) => lateral(e) && e.preventDefault(), true);
  window.addEventListener(
    'mouseup',
    (e) => {
      const d = lateral(e);
      if (!d) return;
      e.preventDefault();
      e.stopPropagation();
      navegar(d);
    },
    true,
  );
  window.addEventListener(
    'keydown',
    (e) => {
      const d: Direccion | null = e.key === 'BrowserBack' ? 'atras' : e.key === 'BrowserForward' ? 'adelante' : null;
      if (!d) return;
      e.preventDefault();
      navegar(d);
    },
    true,
  );

  // Historial trampa: [0, 1 (actual), 2].
  history.replaceState({ hialo: 0 }, '');
  history.pushState({ hialo: 1 }, '');
  history.pushState({ hialo: 2 }, '');
  history.back();
  window.addEventListener('popstate', (e) => {
    const pos = (e.state as { hialo?: number } | null)?.hialo;
    if (pos === 0) history.forward();
    else if (pos === 2) history.back();
    else return;
    // Si el botón ya se atendió arriba, solo se vuelve a la entrada del medio.
    if (performance.now() - ultima < 400) return;
    navegar(pos === 0 ? 'atras' : 'adelante');
  });
}
