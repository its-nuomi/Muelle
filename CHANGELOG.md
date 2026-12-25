# Changelog / Cambios

Each release lists its changes in English and in Spanish. The release workflow
copies the section of the version being published into the GitHub release.

Cada versión lista sus cambios en inglés y en español. El flujo de publicación
copia la sección de la versión que se publica a la release de GitHub.

## [0.1.51]

### English

- Typing in Start no longer makes Search appear off to one side or in the top
  left corner after Start was opened from the Dock.
- The Dock's media card has a button to go back to the previous track, beside
  play and next. When the Dock runs out of room and shortens the card, only
  play and next stay; the player still has all three.
- In Settings → Dock, every Dock card shows what it looks like beside its
  switch, so you can tell them apart at a glance.
- Desktop icons no longer split across two displays when Muelle starts or
  quits after you gathered them on one. Windows brought back the layout it
  remembered from before, and Muelle returned only some of the icons; now it
  returns them all, and checks that they stay (#292).
- The notification bell, in the menu bar and in the Dock's status card, is
  crossed out while Windows is on do not disturb or has notifications off. On
  Windows 10 only the latter shows. Suggested by @PaulCopet (#225).
- You can type in the music search, and use the other popups' keys, with Quick
  Settings or another Windows panel open: the panel closes and the popup gets
  the keyboard. The weather panel now opens and menus stay open there too.
- The music list opens and its search takes the keyboard in the menu bar of
  every display, not only the primary one.
- App icons have smooth edges in Launchpad, the search and the Dock: those of
  web apps, shortcuts and many programs showed a bright, jagged outline
  (#327).
- Drag a tray icon along the menu bar to reorder them. The order is the same on
  every display and stays after a restart, and an app you close comes back to
  its place. Windows' own order does not change (#329).
- A right click on the menu bar's hidden icons arrow opens Windows' taskbar
  settings, where you choose which icons stay visible (#329).
- The Dock's clock is easier to read on a side Dock: the date and the AM/PM
  marker are nearly as large as the time, in the same space. Text on the clock
  and weather cards is sharper on every Dock (#331).
- Settings is easier to scan: colored icons for what the search finds and
  where it looks, names that no longer break in two, one color for every
  switch, and the island's options lined up as a plain list.
- When an app's unread badge goes up, its Dock icon now bounces and a hidden
  Dock comes out, not only when the app flashes its taskbar button (#322).
- Once a day the mascot comes back from a trip with a postcard. It carries the
  envelope on the Dock and in the menu bar until you click it: the envelope
  opens, and the card shows where it has been and turns over to its message.
  There are special ones for Christmas and New Year, and a few rare places.
  A right click on the mascot, then Postcards, opens the album with those
  you have received.
- Concentrate with the mascot: a right click on it, or on an empty part of the
  Dock, starts 25 or 50 minutes. The time left shows in the menu bar, or in a
  Dock card without one, and the mascot works at its laptop meanwhile. When
  the time is up it celebrates and a break of 5 or 10 minutes starts.
- The genie no longer makes VALORANT and other games crash as they close. The
  previous fix had its helper refuse to stay in a game, but the anti-cheat
  crashed the game while Windows was still loading it. Muelle now gives it
  only to the apps shown in the Dock, one by one, and never to a game
  installed by a launcher (#306).
- For the holidays, the Dock wears a Santa hat. Beside it snow falls, and there
  is frost and cold mist on the glass.
- An app that stays in the notification area when its window is closed, such as
  WeChat, Discord or Steam, keeps its icon and its dot in the Dock until it
  quits. A click on it brings its window back through the app's own shortcut,
  so WeChat no longer asks to sign in again. Thanks to @andy0532 (#328).

### Español

- Al escribir en Inicio, la búsqueda ya no aparece desplazada a un lado ni en
  la esquina superior izquierda después de abrir Inicio desde el Dock.
- La tarjeta multimedia del Dock tiene un botón para volver a la pista
  anterior, junto a reproducir y siguiente. Si al Dock le falta espacio y
  acorta la tarjeta, quedan solo reproducir y siguiente; el reproductor sigue
  teniendo los tres.
- En Ajustes → Dock, cada tarjeta del Dock muestra cómo es junto a su
  interruptor, para reconocerlas de un vistazo.
- Los iconos del escritorio ya no se reparten entre dos pantallas al abrir o
  cerrar Muelle después de juntarlos en una. Windows recuperaba la colocación
  que recordaba de antes y Muelle solo devolvía algunos; ahora los devuelve
  todos y comprueba que se quedan (#292).
- La campana de notificaciones, en la barra superior y en la tarjeta de estado
  del Dock, aparece tachada mientras Windows está en «No molestar» o tiene las
  notificaciones apagadas. En Windows 10 solo se ve lo segundo. Idea de
  @PaulCopet (#225).
- Se puede escribir en el buscador de música, y usar las teclas de los demás
  paneles de Muelle, con Configuración rápida u otro panel de Windows abierto:
  ese panel se cierra y el de Muelle recibe el teclado. Ahí también se abre ya
  el panel del tiempo y los menús no se cierran solos.
- La lista de música se abre y su buscador recibe el teclado en la barra
  superior de todas las pantallas, no solo en la principal.
- Los iconos tienen el contorno suave en Launchpad, la búsqueda y el Dock: los
  de aplicaciones web, accesos directos y muchos programas mostraban un borde
  claro y dentado (#327).
- Arrastra un icono de la bandeja por la barra superior para reordenarlos. El
  orden es el mismo en todas las pantallas y se conserva al reiniciar, y una
  app que cierras vuelve a su sitio. El orden de Windows no cambia (#329).
- El clic derecho en la flecha de iconos ocultos de la barra superior abre los
  ajustes de la barra de tareas de Windows, donde eliges qué iconos quedan a
  la vista (#329).
- El reloj del Dock se lee mejor en un Dock lateral: la fecha y el «a. m./p. m.»
  son casi tan grandes como la hora, en el mismo espacio. El texto de las
  tarjetas del reloj y del clima es más nítido en cualquier Dock (#331).
- Ajustes se lee mejor: iconos de color para lo que encuentra la búsqueda y
  dónde busca, nombres que ya no se parten en dos, un solo color para todos
  los interruptores y las opciones de la isla alineadas como una lista.
- Cuando sube la insignia de no leídos de una app, su icono del Dock ahora
  rebota y un Dock oculto aparece, no solo cuando la app parpadea en la barra
  de tareas (#322).
- Una vez al día la mascota vuelve de viaje con una postal. Lleva el sobre en
  el Dock y en la barra superior hasta que haces clic en ella: el sobre se
  abre, y la postal enseña dónde ha estado y se gira para mostrar su mensaje.
  Hay especiales de Navidad y Año Nuevo, y algunos lugares raros. Con clic
  derecho en la mascota → Postales se abre el álbum con las que has recibido.
- Concéntrate con la mascota: el clic derecho en ella, o en una parte vacía
  del Dock, inicia 25 o 50 minutos. El tiempo que queda se ve en la barra
  superior, o en una tarjeta del Dock si no la usas, y la mascota trabaja
  mientras tanto con su portátil. Al terminar lo celebra y empieza un descanso
  de 5 o 10 minutos.
- El genio ya no hace que VALORANT y otros juegos fallen al cerrarse. Con la
  corrección anterior, su ayudante se negaba a quedarse en un juego, pero el
  antitrampas lo hacía fallar mientras Windows aún lo cargaba. Ahora Muelle se
  lo da solo a las aplicaciones que salen en el Dock, una a una, y nunca a un
  juego instalado por un lanzador (#306).
- Por las fiestas, el Dock lleva un gorro de Papá Noel. A su lado cae nieve, y
  el cristal tiene escarcha y vaho frío.
- Una app que se queda en la bandeja al cerrar su ventana, como WeChat, Discord
  o Steam, conserva su icono y su punto en el Dock hasta que termina. Al hacer
  clic, su ventana vuelve mediante el acceso directo de la propia app, y WeChat
  ya no pide iniciar sesión otra vez. Gracias a @andy0532 (#328).

## [0.1.50]

### English

- No more thin line at the top of the screen while a maximized window flies
  into or out of the Dock with the genie effect (#319).
- A media player for the Dock, for those who hide the menu bar: a card like
  the weather's with the cover, title, progress, play and next. A click on
  the cover or title opens the same player as the menu bar, with volume and
  your PC's music. It is off by default, in Settings → Dock, works with or
  without the menu bar, and can be dragged beside the weather and the clock
  (#314).
- Your AI plans' usage in the Dock, also without the menu bar: one card whose
  layout follows how many AIs are open. One shows its limits with the time
  left until each resets; two share the card, a row each; three or more become
  rings. Click it for the same panel as the menu bar's, or drag it to reorder
  the cards. It is off by default, in Settings → Dock, and hides when no AI is
  open (#314).
- The rest of what the menu bar shows, in the Dock as cards, for those who
  hide the bar: the system status (network, volume, hidden icons, language,
  battery, and optionally notifications and the charge of your mouse,
  keyboard and headset), a live system monitor, and a file shelf that keeps
  a copy of what you drop on it until you drag it out. All are off by default
  and work with or without the menu bar (#314).
- Without the menu bar, Claude Code's notices now appear over the Dock, and
  the mascot reacts there to the network and to your AI limits (#314).
- The Dock's cards also show on the Docks of your other displays, their
  popups open on the display you click, and they get shorter when there is
  not enough room for all of them.
- Settings → Dock gathers every card in one section, with a single preview of
  the ones that are on and each card's options under it.
- Accessory battery now reads the Razer BlackShark V3 Pro through its
  HyperSpeed dongle (#316).
- Your own phrases in the menu bar, beside the status icons, as a card in the
  Dock, or in both: write up to six in Settings, keep one or let them change
  every hour or every day, and click the phrase to choose another. In the bar
  it takes the size of the date and only the room left free. Off by default
  (#320).
- Quick Settings and the other Windows panels opened from the menu bar are no
  longer cut off on a display with a different scale from the main one. The
  0.1.49 fix only moved them; now they also get the size they need there
  (#308).
- Muelle starts sooner after signing in: the apps pinned to the Windows
  taskbar are read in the background, so a busy disk no longer delays or
  freezes the Dock. Thanks to @daniloofrs for finding and measuring it (#321).
- In Settings → Dock, the File Explorer and Start icon choices show only the
  icon you are choosing, without the other one beside it.

### Español

- Ya no aparece una línea fina arriba de la pantalla mientras una ventana
  maximizada entra o sale del Dock con el efecto genio (#319).
- Un reproductor multimedia para el Dock, para quien oculta la barra
  superior: una tarjeta como la del clima con la carátula, el título, el
  progreso, reproducir y siguiente. Un clic en la carátula o el título abre
  el mismo reproductor de la barra superior, con el volumen y la música de tu
  PC. Viene desactivado, en Ajustes → Dock, funciona con o sin la barra
  superior y se puede arrastrar junto al clima y el reloj (#314).
- El uso de tus planes de IA en el Dock, también sin la barra superior: una
  tarjeta cuyo diseño depende de cuántas IA haya abiertas. Una sola muestra
  sus límites con el tiempo que falta para que se reinicien; dos comparten la
  tarjeta, una fila cada una; tres o más pasan a anillos. Un clic abre el
  mismo panel de la barra superior y se puede arrastrar para reordenar las
  tarjetas. Viene desactivado, en Ajustes → Dock, y se oculta si no hay
  ninguna IA abierta (#314).
- El resto de lo que muestra la barra superior, en el Dock y como tarjetas,
  para quien la oculta: el estado del sistema (red, volumen, iconos ocultos,
  idioma, batería y, si quieres, las notificaciones y la carga del ratón, el
  teclado y los auriculares), un monitor del sistema en vivo y una estantería
  que guarda una copia de los archivos que sueltes hasta que los arrastres
  fuera. Vienen desactivados y funcionan con o sin la barra superior (#314).
- Sin la barra superior, los avisos de Claude Code aparecen sobre el Dock, y
  la mascota reacciona allí a la red y a tus límites de IA (#314).
- Las tarjetas del Dock salen también en los Docks de tus otras pantallas, sus
  paneles se abren en la pantalla donde haces clic y se acortan cuando no
  caben todas.
- Ajustes → Dock reúne todas las tarjetas en una sola sección, con una única
  vista previa de las que están activas y las opciones de cada una debajo.
- La batería de accesorios lee ahora los Razer BlackShark V3 Pro a través de
  su receptor HyperSpeed (#316).
- Tus propias frases en la barra superior, junto a los iconos de estado, en
  una tarjeta del Dock o en los dos sitios: escribe hasta seis en Ajustes,
  deja una fija o haz que cambien cada hora o cada día, y haz clic en la frase
  para elegir otra. En la barra usa el tamaño de la fecha y sólo el espacio
  que quede libre. Viene desactivado (#320).
- Configuración rápida y los demás paneles de Windows que se abren desde la
  barra superior ya no salen cortados en una pantalla con otra escala que la
  principal. El arreglo de la 0.1.49 sólo los movía; ahora también reciben el
  tamaño que necesitan allí (#308).
- Muelle arranca antes al iniciar sesión: las apps fijadas en la barra de
  Windows se leen en segundo plano, así que un disco ocupado ya no retrasa ni
  congela el Dock. Gracias a @daniloofrs por encontrarlo y medirlo (#321).
- En Ajustes → Dock, las opciones del icono del Explorador y de Inicio muestran
  solo el icono que eliges, sin el otro al lado.

## [0.1.49]

### English

- The mascot has a new act, on the Dock and on its visits to the menu bar:
  it puts on pixel sunglasses, which drop onto its face and catch the light,
  and nods to a beat before taking them off. The girl wears heart-shaped
  ones, and the capybara gets a yuzu on its head and sways slowly with its
  eyes closed. Like the other acts, it runs in the compositor and costs
  nothing between acts.

- On the website, the row of mascots to pick from plays the same act, one
  after another, drawn from the Dock's own art and timeline.

- Going back to a virtual desktop no longer replays the Genie effect for the
  windows that were already minimized there. Thanks to @daniloofrs (#311).

- Desktop icons stay on their own display when Muelle starts, quits or
  changes the space it reserves. With two displays, Windows moved the icons
  that no longer fit to the other display; Muelle now notes where they were
  and puts those back on their own display, in the nearest free spot (#292).

- The media island no longer shows a song from your music library at every
  start as if it were playing. With "Always show media island" on, it now
  reads "Not playing" until you play something, and after a restart it only
  brings back a song you actually played, paused where you left it (#307).

- The genie no longer loads its helper into games. Anti-cheats such as
  VALORANT's unload it, and the game then crashed as it closed. Programs
  installed by a game launcher (Steam, Epic, Riot, Xbox, EA, Ubisoft, GOG,
  Rockstar) are left out; their minimizes still animate (#306).

- Windows panels opened from the menu bar, such as Quick Settings, now fit
  on a display with a different scale from the main one, instead of
  reaching past its bottom and right edges (#308).

- In Settings, the Icon style previews now show the File Explorer and Start
  icons you picked, as the Dock draws them: Finder cut to the tile and
  dimmed on dark tiles, and the Windows logo on its own.

### Español

- La mascota tiene una acción nueva, en el Dock y en sus visitas a la barra
  superior: se pone unas gafas de sol pixeladas, que le caen sobre la cara y
  brillan, y mueve la cabeza al ritmo antes de quitárselas. La chica lleva
  unas de corazón, y a la capibara le cae un yuzu en la cabeza y se balancea
  despacio con los ojos cerrados. Como las demás acciones, la anima el
  compositor y no gasta nada entre acción y acción.

- En la web, la fila de mascotas para elegir hace la misma acción, una tras
  otra, con el mismo dibujo y la misma animación que el Dock.

- Al volver a un escritorio virtual, las ventanas que ya estaban minimizadas
  en él no repiten el efecto Genie. Gracias a @daniloofrs (#311).

- Los iconos del escritorio se quedan en su pantalla cuando Muelle se abre,
  se cierra o cambia el espacio que reserva. Con dos pantallas, Windows
  pasaba a la otra los iconos que ya no cabían; ahora Muelle anota dónde
  estaban y los devuelve a su pantalla, en el hueco libre más cercano (#292).

- La isla multimedia ya no muestra al arrancar una canción de tu biblioteca
  como si estuviera sonando. Con «Mostrar siempre el reproductor» activado,
  ahora dice «Sin reproducción» hasta que pongas algo, y tras reiniciar solo
  recupera una canción que de verdad escuchaste, en pausa donde la dejaste
  (#307).

- El efecto genio ya no carga su ayudante en los juegos. Los antitrampas,
  como el de VALORANT, lo descargan, y el juego fallaba al cerrarse. Se
  excluyen los programas instalados por una tienda de juegos (Steam, Epic,
  Riot, Xbox, EA, Ubisoft, GOG, Rockstar); al minimizarlos se siguen
  animando (#306).

- Los paneles de Windows que se abren desde la barra superior, como
  Configuración rápida, ahora caben en una pantalla con otra escala que la
  principal, en lugar de salirse por abajo y por la derecha (#308).

- En Ajustes, las vistas previas de Estilo de los iconos muestran ahora los
  iconos del Explorador de archivos y de Inicio que elegiste, como los
  dibuja el Dock: Finder recortado a la baldosa y atenuado en las oscuras, y
  el logo de Windows solo.

## [0.1.48]

### English

- Telegram Desktop and AyuGram open from the Dock again. Muelle started apps
  with their path in lowercase, and apps that tell their running copy by its
  exact path, as Telegram does, took it for another one and failed to start.
  Apps now start with their path as it is on disk (#300, #302).

- File Explorer pinned on the Windows taskbar no longer adds a second
  Explorer icon to the Dock that keeps bouncing for ten seconds; an existing
  one turns into the Dock's own Explorer. Explorer also stops bouncing as soon
  as its window opens (#301).

- Typing in Start no longer moves the search panel far to the right. With
  Start aligned to the left, Muelle centred Windows Search on the display;
  it now opens where Windows puts it, next to Start.

- The menu bar no longer stays a flat dark colour after signing in. When the
  lock screen still covered the desktop as Muelle started, the bar's glass
  sampled nothing; it is sampled again once the desktop shows.

- The reversible scene in the website is clearer on phones: fewer Dock icons
  keep the mockup readable, and the Dock uses the same glass surface as the
  header.

- The website is now consistently dark and no longer switches themes with the
  browser or operating system preference.

### Español

- Telegram Desktop y AyuGram vuelven a abrirse desde el Dock. Muelle abría
  las apps con su ruta en minúsculas, y las apps que reconocen su copia
  abierta por la ruta exacta, como Telegram, la tomaban por otra y no
  llegaban a abrirse. Ahora se abren con la ruta tal como está en el disco
  (#300, #302).

- El Explorador de archivos anclado en la barra de Windows ya no añade al
  Dock un segundo icono del Explorador que rebota diez segundos; el que ya
  estaba pasa a ser el Explorador propio del Dock. El Explorador también deja
  de rebotar en cuanto se abre su ventana (#301).

- Escribir en Inicio ya no desplaza el panel de búsqueda muy a la derecha.
  Con Inicio alineado a la izquierda, Muelle centraba la Búsqueda de Windows
  en la pantalla; ahora se abre donde la pone Windows, junto a Inicio.

- La barra superior ya no se queda de un color oscuro plano al iniciar
  sesión. Si la pantalla de bloqueo aún tapaba el escritorio cuando Muelle
  arrancaba, el cristal de la barra no captaba el fondo; ahora vuelve a
  captarlo en cuanto se ve el escritorio.

- La escena reversible del sitio web se lee mejor en teléfonos: menos iconos
  mantienen el Dock ilustrativo legible y usa la misma superficie de cristal
  que el Dock del encabezado.

- El sitio web ahora mantiene siempre el modo oscuro y ya no cambia de tema
  según la preferencia del navegador o del sistema.

## [0.1.47]

### English

- Turkish is now available in Settings, the Dock, the menu bar, search and
  weather. Automatic selects it when Windows is in Turkish.

- Typing in Start opened on a second display no longer jumps to the primary
  one: the search results stay on Start's display.

- The menu bar's hidden icons arrow opens them on the first click again.
  Muelle could not find Windows' own arrow and fell back to keyboard
  shortcuts, which often did nothing the first time (#291).

- Desktop icons no longer move to another display when Muelle starts or
  updates. The dock reserved its space while the Windows taskbar still held
  the bottom edge, and Windows moved the icons that no longer fit (#292).

- Start opened from the dock rests just above the dock, as with the Windows
  key, instead of above the magnified icon at the top of the screen (#293).

- With intelligent hiding, clicking the desktop no longer brings a Dock out
  over a maximized window on its display. With nothing in front, each Dock
  stays hidden while a window on screen reaches into it (#295).

- The menu bar speaker's right-click menu opens Windows' volume mixer, next
  to its sound devices and settings (#296).

### Español

- El turco ya está disponible en Ajustes, el Dock, la barra superior, la
  búsqueda y el clima. Automático lo elige cuando Windows está en turco.

- Escribir en Inicio abierto en una segunda pantalla ya no salta a la
  principal: los resultados de búsqueda se quedan en la pantalla de Inicio.

- La flecha de iconos ocultos de la barra superior vuelve a abrirlos al
  primer clic. Muelle no encontraba la flecha de Windows y recurría a atajos
  de teclado, que a menudo no hacían nada la primera vez (#291).

- Los iconos del escritorio ya no se pasan a otra pantalla al iniciar o
  actualizar Muelle. El Dock reservaba su espacio mientras la barra de
  Windows aún ocupaba el borde inferior, y Windows movía los iconos que ya no
  cabían (#292).

- Inicio abierto desde el Dock queda justo encima del Dock, como con la
  tecla Windows, y no sobre el icono ampliado pegado al borde superior (#293).

- Con la ocultación inteligente, hacer clic en el escritorio ya no saca un
  Dock encima de una ventana maximizada de su pantalla. Sin nada delante,
  cada Dock sigue oculto mientras una ventana en pantalla lo alcance (#295).

- El menú del clic derecho en el altavoz de la barra superior abre el
  mezclador de volumen de Windows, junto a sus dispositivos y su
  configuración (#296).

## [0.1.46]

### English

- Settings → Dock can show File Explorer with macOS's Finder icon, and Start
  as the Windows logo alone, in light greys and with no tile. Windows' own
  pictures stay the default.

- The dock starts much sooner after signing in to Windows. Checking that
  pinned Store apps are still installed asked the Windows shell, which can
  take seconds per app while it starts; it now asks Windows' package list,
  which answers at once. Icons also appear right away from what Muelle
  saved last time, and are checked afterwards: they no longer stay grey
  while the first app reads the Start menu's shortcuts.

- On mobile screens, the header no longer shows FAQ and keeps GitHub visible.
  FAQ remains available from the Apps launchpad.

### Español

- En Ajustes → Dock se puede mostrar el Explorador de archivos con el icono
  del Finder de macOS, e Inicio como el logo de Windows solo, en grises
  claros y sin fondo. Por defecto siguen los iconos de Windows.

- El dock aparece mucho antes al iniciar sesión en Windows. Comprobar que
  las apps de la Store fijadas siguen instaladas preguntaba al shell de
  Windows, que mientras arranca puede tardar segundos por app; ahora se
  pregunta a la lista de paquetes de Windows, que responde al instante. Los
  iconos también salen enseguida con lo que Muelle guardó la última vez y
  se comprueban después: ya no se quedan grises mientras la primera app
  lee los accesos directos del menú Inicio.

- En dispositivos móviles, el encabezado ya no muestra FAQ y mantiene GitHub
  visible. FAQ sigue disponible desde el Launchpad de Apps.

## [0.1.45]

### English

- Updating no longer fails with "Failed to kill Muelle" when Settings is
  still running: the installer now closes it itself, right after the dock
  (issue #286, thanks @ShreecharanDhandapani for the diagnosis).

- With energy saver on (or Windows transparency off) the dock's menus and
  panels are nearly opaque, so the windows behind them no longer show
  through their items. With the blur on, nothing changes.

- The system menu can optionally include Lock Screen and Sign Out. The
  additional actions are off by default and can be enabled in Settings →
  Menu Bar → Extras (#284).

- The battery menu now has a Battery saver toggle. It follows Windows' state,
  is disabled while AC power is connected, and preserves and restores the
  original battery threshold (#283).

- The menu bar shows the battery of the Razer DeathAdder V3 HyperSpeed. Its
  battery report sits on the last of its 12 USB connections Windows lists,
  and Muelle only looked at the first 8 (issue #263, thanks @nishantawasthi
  for finding it).

- The island has a shelf: drop files on the menu bar and it keeps a copy of
  each, to drag into any app later. A capsule beside the island shows how
  many it holds and the newest one's thumbnail; click it to see them all.
  Click a file to open it, drag it out to copy it somewhere else, or remove
  it with its ×. Files up to 512 MB each, 2 GB and 16 files in all; folders
  are not kept. The copies live in `%LOCALAPPDATA%\Muelle\Shelf` and are
  deleted when Muelle quits. It can be turned off in Settings → Island →
  Shelf.

### Español

- Actualizar ya no falla con «Failed to kill Muelle» cuando Ajustes sigue
  abierto: el instalador ahora lo cierra él mismo, justo después del dock
  (issue #286, gracias a @ShreecharanDhandapani por el diagnóstico).

- Con el ahorro de energía activo (o la transparencia de Windows apagada),
  los menús y paneles del dock son casi opacos, así que ya no se leen a
  través de ellos las ventanas de detrás. Con el desenfoque activo, no
  cambia nada.

- El menú del sistema puede incluir opcionalmente Bloquear pantalla y Cerrar
  sesión. Las acciones adicionales están desactivadas por defecto y se pueden
  activar en Ajustes → Barra superior → Extras (#284).

- El menú de batería ahora incluye un interruptor para el ahorro de batería.
  Sigue el estado de Windows, se deshabilita con alimentación AC y conserva y
  restaura el umbral original (#283).

- La barra superior muestra la batería del Razer DeathAdder V3 HyperSpeed.
  Su informe de batería está en la última de las 12 conexiones USB que
  Windows anuncia, y Muelle solo miraba las 8 primeras (issue #263, gracias
  a @nishantawasthi por encontrarlo).

- La isla tiene una estantería: suelta archivos sobre la barra superior y
  guarda una copia de cada uno para arrastrarla después a cualquier
  aplicación. Una cápsula junto a la isla muestra cuántos hay y la miniatura
  del último; haz clic en ella para verlos todos. Haz clic en un archivo para
  abrirlo, arrástralo fuera para copiarlo a otro sitio o quítalo con su ×.
  Hasta 512 MB por archivo, 2 GB y 16 archivos en total; las carpetas no se
  guardan. Las copias se guardan en `%LOCALAPPDATA%\Muelle\Shelf` y se borran
  al salir de Muelle. Se puede desactivar en Ajustes → Isla → Estantería.

## [0.1.44]

### English

- The mascot walking on the dock no longer shows up in screenshots and screen
  recordings, where it covered the dock: it stays on screen, and the capture
  shows what is behind it. Under or in the menu bar it is captured as usual.
- Minimizing a window with the genie effect no longer flashes the desktop
  before the animation starts, on any refresh rate (#249). Thanks to
  @ManojMharana for the approach and to the testers who confirmed it. The dock now hears
  of a minimize before Windows hides the window, through a small hook
  (`muelle_hook.dll`) that Windows loads into the programs on the desktop
  while the genie is on: the window waits a few milliseconds for its
  stand-in. Turning the genie off removes the hook. Programs run as
  administrator are not hooked and keep the earlier behavior.
- Persian is now available in Settings, the Dock, search and weather, with
  right-to-left layout like Arabic, and the README has a Persian edition
  (README.fa.md).
- The Hidden Icons hover tooltip is moved below the flyout on more
  setups: Windows 10's classic tooltip is recognised, a flyout opened
  straight from Explorer is adopted, the tooltip is re-checked a few
  times while it settles, and if moving it is refused it is hidden
  instead of covering the icon (follow-up to #258).
- The animated Dock shimmer can be turned off from Settings → Dock → Dock
  shimmer. It also respects the Windows animation setting.
- Windows account links whose profile icon is unavailable now keep a stable
  background when shown in the Dock.
- Installer signing and verification now have clearer guardrails and bounded
  timeouts, so signing or verification cannot wait indefinitely.

### Español

- La mascota que camina por el dock ya no sale en las capturas ni en las
  grabaciones de pantalla, donde tapaba el dock: sigue en pantalla y la captura
  muestra lo que hay detrás. Bajo la barra superior o dentro de ella sale como
  siempre.
- Al minimizar una ventana con el efecto genio, el escritorio ya no parpadea
  antes de que empiece la animación, con cualquier frecuencia de pantalla
  (#249). Gracias a @ManojMharana por el enfoque y a quienes lo probaron. El dock
  se entera de la minimización antes de que Windows oculte la ventana,
  mediante un pequeño gancho (`muelle_hook.dll`) que Windows carga en los
  programas del escritorio mientras el genio está activado: la ventana espera
  unos milisegundos a su sustituta. Al desactivar el genio se quita el
  gancho. Los programas ejecutados como administrador no llevan el gancho y
  siguen como antes.
- El persa ya está disponible en Ajustes, el Dock, la búsqueda y el clima,
  con diseño de derecha a izquierda como el árabe, y el README tiene una
  edición en persa (README.fa.md).
- El tooltip al pasar el cursor sobre los iconos ocultos se mueve debajo
  del panel en más configuraciones: se reconoce el tooltip clásico de
  Windows 10, se adopta un panel abierto directamente desde Explorer, el
  tooltip se vuelve a comprobar unas veces mientras se asienta y, si el
  movimiento es rechazado, se oculta en lugar de cubrir el icono
  (continuación de #258).
- Se puede desactivar el brillo animado del Dock desde Ajustes → Dock →
  Brillo del Dock. También respeta el ajuste de animaciones de Windows.
- Los enlaces de las cuentas de Windows que pierden el icono de perfil ahora
  tienen un fondo más estable al mostrarse en el Dock.
- La firma y verificación de instaladores ahora tienen controles más claros
  y tiempos máximos acotados, para evitar que una firma o una verificación
  quede esperando indefinidamente.

## [0.1.43]

### English

- Minimizing a window with the genie effect no longer flashes the desktop on
  most minimizes, also on 120 and 240 Hz displays: everything the window's
  stand-in needs is now ready while the window is still at the front, so it
  shows in under a third of the time it took in 0.1.42. An empty,
  click-through window waits for it on the dock's display while the genie is
  on, and steps aside while an app is full screen there.
- USB accessory monitoring now finds compatible mouse and headset batteries
  more reliably and keeps their readings up to date in the menu bar.
- OpenCode 2.6.3 and newer desktop builds are detected through their renamed
  Windows executables, restoring the OpenCode Go usage display.
- Enclosed Dock icons can be resized from 75% to 125%, and the System gear in
  Settings has a smaller, balanced glyph.
- Dark media and AI usage popups are now on by default.
- Arabic settings now keep the window controls on the left while moving the
  sidebar and content to right-to-left layout.
- The Dock's glass gains a subtle, continuous highlight sweep that pauses
  while hidden or while Windows animations are disabled.
- The website Dock has smoother magnification and an optional ambient video
  background around the hero Dock.

### Español

- Al minimizar una ventana con el efecto genio, el escritorio ya no parpadea
  en la mayoría de los casos, también en pantallas de 120 y 240 Hz: todo lo
  que necesita la ventana que la sustituye está listo mientras la ventana
  sigue al frente, así que aparece en menos de un tercio del tiempo que
  tardaba en 0.1.42. Una ventana vacía, que no recibe clics, la espera en la
  pantalla del dock mientras el genio está activado y se aparta cuando una app
  está en pantalla completa allí.
- La batería de ratones y auriculares compatibles ahora se detecta con mayor
  fiabilidad por USB y se mantiene actualizada en la barra superior.
- OpenCode 2.6.3 y las versiones nuevas se detectan por sus ejecutables de
  Windows renombrados, recuperando el uso de OpenCode Go.
- Los iconos con fondo en el Dock pueden ajustarse entre 75 % y 125 %, y el
  engranaje de Sistema en Ajustes tiene un tamaño más equilibrado.
- Los popups oscuros de multimedia y uso de IA están activados por defecto.
- En árabe, Ajustes mantiene los controles de ventana a la izquierda y mueve
  la barra lateral y el contenido a la dirección de derecha a izquierda.
- El vidrio del Dock tiene un reflejo suave que se desplaza continuamente y se
  pausa al ocultarse o si Windows tiene desactivadas las animaciones.
- El Dock del sitio web tiene una amplificación más suave y un vídeo ambiental
  opcional alrededor del Dock del héroe.

## [0.1.42]

### English

- Minimizing a window with the genie effect flashes the desktop far less
  often before the animation starts, most of all on 120 and 144 Hz displays:
  the window that stands in for it is now ready before the minimize, so it
  shows in about a third of the time it took.

### Español

- Al minimizar una ventana con el efecto genio, el escritorio parpadea mucho
  menos antes de que empiece la animación, sobre todo en pantallas de 120 y
  144 Hz: la ventana que la sustituye ya está lista antes de minimizar, así
  que aparece en un tercio del tiempo que tardaba.

### English

- Input languages and IME modes use a single compact badge (showing the IME
  glyph directly, such as `中` or `A`, or the language code such as `EN`) with
  optically centered text, keeping neighboring menu bar icons in place without
  excess horizontal padding.

### Español

- El idioma y el modo de entrada usan un único indicador compacto (mostrando
  directamente el símbolo del IME como `中` o `A`, o el código de idioma como
  `EN`) centrado visualmente, manteniendo fijos los iconos vecinos sin márgenes
  excesivos.

### English

- In the Hidden Icons flyout, hovering an icon no longer puts its tooltip
  over the icon itself, where it blocked the click: the tooltip now appears
  below the flyout.

### Español

- En el panel de iconos ocultos, al pasar el cursor sobre un icono su
  descripción ya no aparece sobre el propio icono, donde bloqueaba el clic:
  ahora se muestra debajo del panel.

### English

- The menu bar mirrors live images for tray icons shown in the Windows
  taskbar. Their original app menus open near the menu bar, and hidden icons
  stay in the Windows overflow flyout. Set `menuBarLiveTray` to `false` in
  the configuration file to use the previous tray behavior.
- Opening the Windows overflow flyout keeps the promoted tray icons visible
  while Explorer moves its taskbar controls.
- Input languages and IME modes use a single compact badge (showing the IME
  glyph directly, such as `中` or `A`, or the language code such as `EN`) with
  optically centered text, keeping neighboring menu bar icons in place without
  excess horizontal padding.

### Español

- La barra superior refleja en directo los iconos de bandeja visibles en la
  barra de tareas de Windows. Sus menús se abren cerca de la barra superior y
  los iconos ocultos siguen en el panel de Windows. Configura
  `menuBarLiveTray` en `false` en el archivo de configuración para volver al
  comportamiento anterior.
- Al abrir el panel de iconos ocultos de Windows, los iconos visibles
  permanecen en la barra superior mientras Explorer mueve sus controles.
- El idioma y el modo de entrada usan un único indicador compacto (mostrando
  directamente el símbolo del IME como `中` o `A`, o el código de idioma como
  `EN`) centrado visualmente, manteniendo fijos los iconos vecinos sin márgenes
  excesivos.

## [0.1.41]

### English

- Search can be typed in with an input method such as Microsoft Vietnamese
  Telex: the word being composed shows in the search box as it is typed, and
  the results follow it, instead of nothing showing until the word was
  finished.
- Drag an app or shortcut onto the Dock to pin it where you drop it. Microsoft
  Store apps are supported, and custom shortcut icons are preserved.
- Adjust tiled icon size from 75% to 125% in Settings when icon tiles are
  enabled and Dock spacing is Normal or Spacious.
- Media and AI usage popups can use a dark style that matches the Dynamic
  Island.
- The system menu no longer includes Microsoft Store, Recent Items, Lock, or
  Sign out.
- The System icon in Settings now uses the corrected gear graphic.
- Liquid Glass has more refined reflections and depth in light and dark
  appearances.
- The Start menu is positioned relative to the menu bar without overlapping it
  on Windows 10.
- Weather and clock cards remain visible while Muelle recovers the desktop
  backdrop (#242).

### Español

- Se puede escribir en la búsqueda con un método de entrada como el telex
  vietnamita de Microsoft: la palabra que se compone aparece en el cuadro de
  búsqueda mientras se escribe, y los resultados la siguen, en vez de no verse
  nada hasta terminar la palabra.
- Arrastra una aplicación o un acceso directo al Dock para anclarlo donde lo
  sueltes. Se admiten aplicaciones de Microsoft Store y se conservan los iconos
  personalizados de los accesos directos.
- Ajusta el tamaño de los iconos con mosaico entre 75 % y 125 % en Ajustes si
  están activados y el espaciado del Dock es Normal o Amplio.
- Los recuadros de contenido multimedia y uso de IA pueden usar un estilo
  oscuro a juego con la Isla Dinámica.
- El menú del sistema ya no incluye Microsoft Store, Elementos recientes,
  Bloquear ni Cerrar sesión.
- Se corrigió el icono de engranaje de Sistema en Ajustes.
- Liquid Glass tiene reflejos y profundidad más refinados, con apariencias
  claras y oscuras ajustadas por separado.
- El menú Inicio se posiciona respecto a la barra superior sin superponerse
  con ella en Windows 10.
- Las tarjetas del clima y del reloj siguen visibles mientras Muelle recupera
  el fondo de escritorio (#242).

## [0.1.40]

### English

- A new install starts with Spotlight only. Updating keeps your chosen style;
  settings saved before there was a choice stay with Spotlight, so the Windows
  key keeps opening Start until you choose Both or Launchpad under Search style.
  The "Search and Launchpad" switch turns search off.
- Launchpad uses less memory: only the icons of its first page are read at
  startup, the rest when it opens, and they are released after it closes.
- Start opens on the display whose dock it was clicked on, centred above the
  dock, instead of always on the main display. An auto-hiding dock comes out
  with Start on Start's display, whatever opened it, and stays out while it is
  open. An option in Settings → Dock has a tap of the Windows key open Start
  on the display with the pointer too.
- The weather card can be drawn on the Dock's glass, like the clock card,
  instead of its blue sky: Settings → Dock → Weather → Style (#201). The
  weather settings show the card as it will look, on your wallpaper.
- Weather can use Windows location automatically or a city you choose. The
  detected city appears in Settings, the Dock and the forecast.
- With "All displays" selected, the Dock appears on each display. Secondary
  Docks now hide around full-screen apps and reveal from their own screen edge.
- A small target in the bottom-right corner shows the desktop while Muelle hides
  the Windows taskbar (#211).
- The Windows taskbar no longer stays on screen beside the Dock after a cold
  start, which happened now and then on slower Windows 10 sign-ins until
  Muelle was restarted (#230). As soon as it shows, by taking the focus or
  sliding in, the Dock hides it again, with no timers or polling.
- With the Dock on "All displays" and automatic or intelligent hiding, the
  Docks on the other displays hide as the main one does and come out at their edge.
  They stayed out and covered the windows under them, which could not be
  reached (#235).
- Quitting or uninstalling Muelle gives the Windows taskbar back as you had
  it. If the Dock had to hide it again while running, its own auto-hide could
  be kept as yours, and the taskbar stayed set to hide on its own after Muelle
  was gone.

### Español

- Una instalación nueva inicia solo con Spotlight. Al actualizar se conserva el
  estilo elegido; la configuración guardada antes de que hubiera opciones sigue
  en Spotlight, así que la tecla Windows abre Inicio hasta que elijas Ambos o
  Launchpad en el estilo de búsqueda. El interruptor «Búsqueda y Launchpad»
  desactiva la búsqueda.
- Launchpad usa menos memoria: al iniciar solo se leen los iconos de su primera
  página, el resto al abrirlo, y se liberan al cerrarlo.
- Inicio se abre en la pantalla del dock donde se pulsó, centrado sobre el
  dock, en vez de siempre en la pantalla principal. Un dock que se oculta solo
  aparece con Inicio en su pantalla, lo abra lo que lo abra, y se queda a la
  vista mientras está abierto. Una opción en Ajustes → Dock hace que la tecla
  Windows abra Inicio también en la pantalla del puntero.
- La tarjeta del clima puede dibujarse sobre el vidrio del Dock, como la del
  reloj, en vez de su cielo azul: Ajustes → Dock → Clima → Estilo (#201). Los
  ajustes del clima muestran la tarjeta tal como se verá, sobre tu fondo de
  pantalla.
- El clima puede usar automáticamente la ubicación de Windows o una ciudad
  elegida. La ciudad detectada aparece en Ajustes, el Dock y el pronóstico.
- Al elegir «Todas las pantallas», el Dock aparece en cada monitor. Los docks
  secundarios ahora se ocultan ante aplicaciones a pantalla completa y vuelven
  a aparecer desde el borde de su propia pantalla.
- Una pequeña zona en la esquina inferior derecha muestra el escritorio cuando
  Muelle oculta la barra de tareas de Windows (#211).
- La barra de tareas de Windows ya no se queda a la vista junto al Dock tras un
  arranque en frío, lo que pasaba de vez en cuando en inicios de sesión lentos
  de Windows 10 hasta reiniciar Muelle (#230). En cuanto aparece, porque toma
  el foco o se desliza, el Dock la vuelve a ocultar, sin temporizadores ni
  sondeos.
- Con el Dock en «Todas las pantallas» y la ocultación automática o
  inteligente, los Docks de las otras pantallas se ocultan como el principal y salen en su
  borde. Se quedaban a la vista y tapaban las ventanas de debajo, que no se
  podían usar (#235).
- Al salir de Muelle o desinstalarlo, la barra de tareas de Windows vuelve
  como la tenías. Si el Dock tenía que volver a ocultarla mientras funcionaba,
  su propia ocultación automática podía guardarse como la tuya, y la barra
  seguía ocultándose sola cuando Muelle ya no estaba.

## [0.1.39]

### English

- The expanded notch keeps its curved top with every theme.
- An option gives the expanded island the colour of the song's cover, as one
  solid shape with its curved top.
- AI usage can show the weekly limit in the bar, or hide the percentages; the
  panel draws a bar for the weekly limit too.
- The card player shows its source switcher on top.
- Some Bluetooth headphones report their battery in a different place from
  other devices: it is now read there too, so it shows.
- The mouse wheel, or two fingers on a touchpad, over the speaker icon or a
  volume slider changes the volume without clicking.
- The popups under the bar's icons open downwards and close upwards, without
  moving to the sides.
- Resting the pointer on the battery or the speaker shows its percentage in
  Windows' own tooltip, and on a clock that shows only the time, the weekday
  and date. The bar stays as it is: nothing opens under the icon.
- Clicking the speaker always opens the volume slider: it sometimes closed at
  once, when another popup of the bar was still closing.
- Opening a menu or popup from the menu bar closes the hidden icons' flyout,
  which stayed open behind it.
- A minimized window's preview in the Dock leaves room for its notification
  badge, an unread count or a dot such as Teams', which showed behind the
  preview (#219).
- The options for the size of the icons and the clock are grouped in their own
  card in Settings.
- The items on the right of the menu bar have their own size and spacing, the
  date its own size, and their icons are even.
- The menu bar clock can show the full date, the weekday and day, or only the
  time.
- A Launchpad, chosen under Settings → Search → Search style: a full-screen grid
  of all apps with a search field, Pinned, Recommended, the user and the power
  button. It takes Start's place: the Windows key and the dock's Start button
  open it, Windows shortcuts such as Win+D keep working, and Ctrl+Esc still
  opens Start. With Both, the shortcut opens the search window and the Windows
  key Launchpad; with Launchpad alone, the shortcut is left free. Hold the left
  button, or right-click, on an app, file or result for its options: open, run
  as administrator, open its location, pin, hide or uninstall it; a held app
  sinks and springs up.
- Launchpad shows the apps pinned to Start, in Start's order, until you pin or
  unpin one in Launchpad itself (Windows lets no other program pin to Start),
  and as recommended only recent files that still exist.
- One Icon style for the Dock and Launchpad, in Settings → Dock:
  each app's own icon, or the same tile for all of them in light, dark, or
  tinted glass in the Windows accent or a colour of your own.
- Launchpad opens over your wallpaper, animated ones such as Wallpaper
  Engine's included, blurred or sharp and dimmed to taste: Settings → Search.
- Programs opened from the Dock or its jump lists, and uninstallers started
  from Launchpad, start in their own folder, as from the Windows taskbar, instead of in Muelle's. Programs
  that look for their files where they start now find them, and Muelle's
  folder is no longer kept in use by everything it opened.
- Copy diagnostics, in Settings next to Updates: copies the Muelle version,
  Windows build, displays and settings, without your location or user name,
  to paste into a bug report. Import settings takes such a report, or a
  config.json, and applies its settings; pinned and recent apps stay, and the
  previous settings are kept in config.json.before-import.
- When Windows blocks location, the Weather settings name the switch to turn on,
  “Let desktop apps access your location” (Muelle has no entry of its own
  there), and points to choosing a city instead.
- The menu bar clock shows seconds when Windows shows them in the taskbar
  clock (Settings → Time & language → Date & time, or Taskbar behaviors on
  older Windows 11).
- The empty Dock context menu no longer includes Show Desktop or Taskbar
  settings.
- The theme picker shows three columns of previews.
- The mascot picker shows four characters per row.
- Spotlight opens with Win+S by default, replacing Windows Search while the
  Spotlight or Both styles are active. Win+Shift+S and Windows' other Win
  shortcuts keep working. After recording another shortcut, *Use Win+S* in
  Settings → Search brings it back, as Windows keeps that combination from
  being recorded.

### Español

- La muesca expandida conserva su curva superior con cualquier tema.
- Una opción hace que la isla expandida tome el color de la carátula, como una
  sola pieza sólida con su curva superior.
- El uso de IA puede mostrar en la barra el límite semanal u ocultar los
  porcentajes; el panel dibuja también la barra del límite semanal.
- La tarjeta del reproductor muestra arriba el cambio de aplicación.
- Algunos audífonos Bluetooth informan su batería en un lugar distinto al de
  otros dispositivos: ahora también se lee allí, y ya aparece.
- La rueda del mouse, o dos dedos en el panel táctil, sobre el icono del
  altavoz o un control de volumen cambia el volumen sin hacer clic.
- Los recuadros bajo los iconos de la barra bajan al abrirse y suben al
  cerrarse, sin moverse hacia los lados.
- Al poner el cursor sobre la batería o el altavoz aparece su porcentaje en la
  información sobre herramientas de Windows, y sobre un reloj con solo la hora,
  el día de la semana y la fecha. La barra no cambia: no se abre nada bajo el
  icono.
- Al pulsar el altavoz siempre se abre el control de volumen: a veces se
  cerraba al instante, si otro recuadro de la barra aún se estaba cerrando.
- Abrir un menú o recuadro desde la barra superior cierra el panel de iconos
  ocultos, que se quedaba abierto detrás.
- La vista previa de una ventana minimizada en el Dock deja sitio a su
  distintivo de notificaciones, un contador o un punto como el de Teams, que
  se veía detrás de la vista previa (#219).
- Las opciones de tamaño de los iconos y del reloj quedan agrupadas en su
  propia tarjeta en Ajustes.
- Los elementos de la derecha de la barra tienen su propio tamaño y
  separación, la fecha su propio tamaño, y sus iconos quedan parejos.
- El reloj de la barra puede mostrar la fecha completa, el día de la semana con
  su número, o solo la hora.
- Un Launchpad, que se elige en Ajustes → Búsqueda → Estilo de búsqueda: una
  cuadrícula a pantalla completa con todas las aplicaciones, un campo de
  búsqueda, Ancladas, Recomendado, el usuario y el botón de encendido. Ocupa el
  lugar de Inicio: lo abren la tecla Windows y el botón Inicio del dock, los
  atajos de Windows como Win+D siguen funcionando y Ctrl+Esc abre Inicio. Con
  Ambos, el atajo abre la ventana de búsqueda y la tecla Windows, Launchpad;
  con Launchpad solo, el atajo queda libre. Mantener pulsado o hacer clic
  derecho sobre una aplicación, archivo o resultado muestra sus opciones:
  abrir, ejecutar como administrador, abrir su ubicación, anclar, ocultar o
  desinstalar.
- Launchpad muestra las aplicaciones ancladas a Inicio, en el orden de Inicio,
  hasta que anclas o desanclas una en el propio Launchpad (Windows no deja que
  otro programa ancle a Inicio), y como recomendados solo archivos recientes
  que siguen existiendo.
- Un solo Estilo de los iconos para el Dock y Launchpad, en Ajustes →
  Dock: el icono de cada app, o el mismo fondo para todas en claro,
  oscuro o cristal teñido con el color de énfasis de Windows o el que elijas.
- Launchpad se abre sobre tu fondo de pantalla, también los animados como los
  de Wallpaper Engine, difuminado o nítido y atenuado al gusto: Ajustes →
  Búsqueda.

- Los programas que se abren desde el Dock o sus listas de accesos, y los
  desinstaladores que se inician desde Launchpad, empiezan en su propia carpeta, como desde la barra de tareas de
  Windows, en lugar de en la de Muelle. Los programas que buscan sus archivos
  donde empiezan ya los encuentran, y la carpeta de Muelle deja de quedar en
  uso por todo lo que abrió.
  
- Copiar diagnóstico, en Ajustes junto a Actualizaciones: copia la versión de
  Muelle, la compilación de Windows, las pantallas y los ajustes, sin tu
  ubicación ni tu nombre de usuario, para pegarlos en un reporte de error.
  Importar ajustes toma un reporte así, o un config.json, y aplica sus ajustes;
  las aplicaciones ancladas y recientes se mantienen y los ajustes anteriores
  quedan en config.json.before-import.
- Cuando Windows bloquea la ubicación, los ajustes de Clima nombran el
  interruptor que hay que activar, «Permitir que las aplicaciones de escritorio accedan a tu
  ubicación» (Muelle no tiene una entrada propia allí), y sugiere elegir una
  ciudad.
- El reloj de la barra de menús muestra los segundos cuando Windows los
  muestra en el reloj de la barra de tareas (Configuración → Hora e idioma →
  Fecha y hora, o Comportamientos de la barra de tareas en versiones
  anteriores de Windows 11).
- El menú del Dock en un espacio vacío ya no incluye «Mostrar escritorio» ni
  la configuración de la barra de tareas.
- El selector de tema muestra las vistas previas en tres columnas.
- El selector de mascotas muestra cuatro personajes por fila.
- Spotlight se abre con Win+S de forma predeterminada y reemplaza la búsqueda
  de Windows mientras está activo el estilo Spotlight o Ambos. Win+Mayús+S y
  los demás atajos de Windows siguen funcionando. Tras grabar otro atajo,
  *Usar Win+S* en Ajustes → Búsqueda lo recupera, ya que Windows no deja
  grabar esa combinación.

## [0.1.38]

### English

- Right-click the menu bar's speaker to choose where the sound goes and which
  microphone records, as the taskbar's sound flyout did: useful when Windows
  does not switch to headphones by itself.
- Click the menu bar's battery to choose Windows' power mode (best power
  efficiency, balanced or best performance), as the taskbar's battery flyout
  did on Windows 10. With a power plan other than Balanced, where Windows
  offers no modes, it opens the battery settings as before.
- Uniform icons, as on macOS: every app, folder and the Trash can sit on the
  same rounded tile as Start, lit from above with a soft shadow, the art
  centered and sized alike (Settings → Dock → Icon style). Art in one color
  becomes a white glyph on a vivid tile of that color; any other art keeps
  its colors on a white tile; icons that are already a square fill their
  tile instead of being framed. Right-click an icon → Icon color to pick
  another color, any color, or no tile for that app. Choosing a color
  redraws that icon alone (#195).
- The weather card in the Dock can be compact: only the temperature and the
  sky, in a shorter card (Settings → Dock → Weather → Compact). A side Dock
  already drew it compact (#198).
- On Windows 10, the menu bar's clock opens the calendar again, as the
  taskbar's clock does, instead of the Action Center (#198).
- Fixed on Windows 10: clicking a folder added with "Add folder to Dock"
  showed nothing in the grid view, because its scroll area used a Windows 11
  clip (#202).

### Español

- Clic derecho en el altavoz de la barra superior para elegir por dónde sale
  el sonido y qué micrófono graba, como en el panel de sonido de la barra de
  tareas: útil cuando Windows no cambia solo a los auriculares.
- Clic en la batería de la barra superior para elegir el modo de energía de
  Windows (máxima eficiencia, equilibrado o máximo rendimiento), como en el
  panel de batería de la barra de tareas de Windows 10. Con un plan de
  energía que no sea Equilibrado, donde Windows no ofrece modos, abre la
  configuración de batería como antes.
- Iconos uniformes, como en macOS: cada app, carpeta y la Papelera pueden ir
  sobre el mismo fondo redondeado que Inicio, iluminado desde arriba y con
  una sombra suave, con el dibujo centrado y del mismo tamaño (Ajustes → Dock
  → Estilo de los iconos). Un dibujo de un solo color pasa a ser un glifo
  blanco sobre un fondo vivo de ese color; cualquier otro conserva sus
  colores sobre un fondo blanco; los iconos que ya son un cuadrado llenan su
  fondo en vez de quedar enmarcados. Clic derecho en un icono → Color del
  icono para elegir otro color, cualquiera, o ningún fondo para esa app.
  Elegir un color redibuja solo ese icono (#195).
- La tarjeta del tiempo en el Dock puede ser compacta: solo la temperatura y
  el cielo, en una tarjeta más corta (Ajustes → Dock → Clima → Compacto). En
  un Dock lateral ya se dibujaba compacta (#198).
- En Windows 10, el reloj de la barra superior vuelve a abrir el calendario,
  como el de la barra de tareas, en vez del Centro de actividades (#198).
- Corregido en Windows 10: al hacer clic en una carpeta añadida con «Añadir
  carpeta al Dock» no aparecía nada en la vista de cuadrícula, porque su zona
  de desplazamiento usaba un recorte de Windows 11 (#202).

## [0.1.37]

### English

- The card player shows a row to switch between sources when more than one
  app is playing.
- The card player has a second row with what the classic player has: the
  music library, the volume (click the speaker to mute), shuffle and repeat
  (off, all, one). The library now opens under the card instead of switching
  to the classic player.
- Refined the card player's library and transport icons with crisp vector
  artwork, improved pixel alignment, and better title placement when a track
  has no artist.
- Right-click the player or AI usage in the island to hide it there, or to
  open the Island page of Settings. Settings can show it again.
- Fixed on Windows 10: the search window's icons (the magnifier, System
  Settings results, web search) were drawn as empty boxes, because it asked
  for Segoe Fluent Icons, which only Windows 11 has (#192).

- New option "Match the window colour" in Settings → Appearance, off by default.
  With the bar always visible and a window maximized on the primary display,
  the bar takes exactly that window's colour, and its text turns dark or
  light to stay readable.
- New option "Island shadow" in Settings → Island, on by default: turn
  it off to remove the shadow under the notch.
- New "Island" section in Settings: the indicator style, island shadow,
  expand on hover and music visualizer moved there from Menu bar.
- The island can be hidden, and placed on the left, in the middle or on the
  right of the bar, as a notch or a bubble.
- AI usage can be separated from the island into its own capsules, on the left,
  in the middle or on the right, together or one per AI. The percentage can be
  drawn classic, as a circle or, with one capsule per AI, as a filling border.
- The space between AIs and between the circle and the percentage can be set by
  hand. Fixed the equalizer running past the island when AI usage is separate.
- New options in Settings → Island: "Player design", classic or a compact card,
  and "Expand as one piece", off by default. With it, opening the panel grows the
  notch as one piece with the top row, each side shows its own content (player or
  AI usage) and the music takes the predominant colour of the cover art.
- AI usage keeps showing the last reading when a quota query is rejected or
  Muelle restarts, until that period resets or you sign out.
- An AI indicator only appears while it has a percentage to show; without one
  the island stands alone.
- New option "Claude notices" in Settings → Island, off by default: while you
  are in another application, the bar shows when Claude Code finishes or needs
  your answer, with a button to open it. Turning it on adds Muelle's hooks to
  Claude Code's settings (a backup is kept); turning it off removes them.

### Español

- La tarjeta del reproductor muestra una fila para cambiar de fuente cuando
  hay más de una aplicación reproduciendo.
- La tarjeta del reproductor tiene una segunda fila con lo que ya tenía el
  clásico: la biblioteca de música, el volumen (clic en el altavoz para
  silenciar), aleatorio y repetición (desactivada, todo, una). La biblioteca
  ahora se abre bajo la tarjeta en vez de cambiar al reproductor clásico.
- Mejorados los iconos vectoriales de la biblioteca y los controles del
  reproductor, su alineación en pantalla y la posición del título cuando la
  pista no tiene artista.
- Clic derecho sobre el reproductor o el uso de IA de la isla para ocultarlo
  ahí mismo, o para abrir la página Isla de Ajustes. Desde Ajustes se puede
  volver a mostrar.
- Corregido en Windows 10: los iconos de la ventana de búsqueda (la lupa,
  los resultados de Configuración de Windows, la búsqueda web) salían como
  cuadros vacíos, porque pedía Segoe Fluent Icons, que solo trae Windows 11
  (#192).

- Nueva opción «Teñir con el color de la ventana» en Ajustes → Apariencia,
  desactivada por defecto. Con la barra siempre visible y una ventana
  maximizada en la pantalla principal, la barra toma exactamente su color,
  y sus letras se vuelven oscuras o claras para que se lean.
- Nueva opción «Sombra de la isla» en Ajustes → Isla, activada por defecto:
  apágala para quitar la sombra bajo el notch.
- Nuevo apartado «Isla» en Ajustes: el estilo del indicador, la sombra de la
  isla, expandir al pasar el cursor y el visualizador de música pasan allí
  desde Barra superior.
- La isla se puede ocultar y poner a la izquierda, al centro o a la derecha de
  la barra, como muesca o como burbuja.
- El uso de IA se puede separar de la isla en sus propias cápsulas, a la
  izquierda, al centro o a la derecha, todas juntas o una por IA. El porcentaje
  se puede ver clásico, en círculo o, con una cápsula por IA, como un borde que
  se va llenando.
- El espacio entre IAs y entre el círculo y el porcentaje se puede ajustar a
  mano. Corregido el ecualizador que se salía de la isla al separar la IA.
- Nuevas opciones en Ajustes → Isla: «Diseño del reproductor», clásico o una
  tarjeta compacta, y «Expandir en una sola pieza», desactivada por defecto. Con
  ella, al abrir el panel la muesca crece como una sola pieza con la fila de
  arriba, cada lado muestra su propio contenido (reproductor o uso de IA) y la
  música toma el color predominante de la carátula.
- El uso de IA sigue mostrando la última lectura si se rechaza una consulta o
  si Muelle se reinicia, hasta que el período se renueve o cierres sesión.
- Cada indicador de IA aparece solo cuando tiene un porcentaje que mostrar;
  sin él, la isla queda sola.
- Nueva opción «Avisos de Claude» en Ajustes → Isla, desactivada por defecto:
  si estás en otra aplicación, la barra muestra cuando Claude Code termina o
  necesita tu respuesta, con un botón para abrirlo. Al activarla agrega los
  avisos de Muelle a la configuración de Claude Code (guarda una copia); al
  apagarla los quita.

## [0.1.36]

### English

- Native glass backdrop blur on Windows 10 (version 1903 and later) for the
  dock, menu bar, popups and search window, using Windows' host backdrop
  composition when transparency effects are on and falling back cleanly to
  solid panels when off or under Battery Saver.
- Kept Genie animations stacked below the top menu bar as well as the Dock,
  ignored repeated clicks on a Dock icon while its animation is still in
  flight, and waited for stationary strip handover and flushed drawings before
  releasing the minimize stand-in thumbnail.
- Fixed Genie effect capture on HDR and Automatic Color Management (ACM)
  displays by capturing via DXGI Desktop Duplication with per-monitor SDR white
  level tone mapping and falling back to GDI when unavailable.
  composition when transparency effects are on (#179).
- Manual themes (Transparent, Dark, Light, Liquid Glass) now stay locked to the
  chosen style even when Windows transparency effects are turned off or Battery
  Saver activates; automatic fallback to solid panels now applies only when the
  theme is set to Auto.
- Added Shuffle (2-state) and Repeat (Off / All / One) controls to the menu bar
  media player popup.
- Added a built-in local music player in the menu bar popup with automatic music
  folder discovery, a custom folder picker in Settings → Menu bar, deterministic
  gradient covers when a track has no embedded artwork, and an "Always show
  local music" toggle.
- Added a virtualized local music library drawer with a draggable pill
  scrollbar, live search with full keyboard and mouse text selection
  (`Ctrl+A/C/X/V`, drag-select, double-click, arrow navigation), reliable
  playback and progress for long (>1 hour) audio files, and automatic
  persistence of the last track, playback position, shuffle, and repeat across
  restarts when "Always show local music" is enabled.
- Updated the Music visualizer setting in Settings → Menu bar to display the
  4-bar preview inline beside the toggle with a clearer description.

### Español

- Cristal translúcido nativo en Windows 10 (versión 1903 y posteriores) para el
  dock, la barra superior, los paneles emergentes y la ventana de búsqueda,
  usando la composición de fondo del sistema cuando los efectos de
  transparencia están activos y volviendo a paneles sólidos cuando se
  desactivan o con el ahorro de batería.
- La animación Genie ahora se mantiene por debajo de la barra superior además
  del Dock, ignora clics repetidos en un icono mientras su vuelo sigue en
  curso y espera la entrega de franjas fijas y el vaciado de dibujo antes de
  retirar la miniatura de respaldo al minimizar.
- Se corrigió la captura del efecto Genie en pantallas con HDR y Administración
  automática del color (ACM) usando DXGI Desktop Duplication con mapeo del
  nivel blanco SDR por monitor y respaldo a GDI cuando no está disponible.
  transparencia están activos (#179).
- Los temas elegidos manualmente (Transparente, Oscuro, Claro, Liquid Glass) ya
  no cambian solos al desactivar la transparencia de Windows o activar el
  ahorro de batería; el cambio automático a panel sólido ahora aplica solo en
  modo Automático.
- Se añadieron los controles de Aleatorio (2 estados) y Repetición
  (Desactivado / Todo / Una) al popup del reproductor multimedia en la barra
  superior.
- Se integró un reproductor de música local en la barra superior con detección
  automática de carpetas de música, selector de carpeta en Ajustes → Barra
  superior, portadas degradadas cuando una canción no tiene carátula incrustada
  y la opción «Música local siempre visible».
- Se añadió la biblioteca musical virtualizada con barra de desplazamiento tipo
  píldora arrastrable, buscador con selección completa de texto con ratón y
  teclado (`Ctrl+A/C/X/V`, arrastrar, doble clic y flechas), reproducción y
  progreso fiables para audios largos (>1 hora), y guardado automático de la
  última canción, su progreso, aleatorio y repetición entre reinicios cuando
  «Música local siempre visible» está activo.
- En Ajustes → Barra superior, la vista previa de 4 barras del visualizador de
  música ahora aparece alineada junto al interruptor con una descripción más
  clara.

## [0.1.35]

### English

- Added Korean language support across the Dock, menu bar, weather, search, and
  Settings (#172).
- New option "Click shows the windows" in Settings → Windows (#173). It is on
  by default, so a click on an app with several windows still shows them to
  pick from. Turn it off and the click brings the app forward with the window
  you used last in front, as the macOS Dock does. With the app already in
  front, each click switches to its next window instead of minimizing it.
- Added a macOS icon style option for the menu bar in Settings → Menu bar →
  Icon style, and simplified icon/menu animations to follow Windows' animation
  effects setting.
- Added the music visualizer equalizer bars to the Bubble island style as well
  as Notch.
- Updated the menu bar battery icon colors to match Windows 11: green while
  charging, red when critically low (≤ 6 %, taking priority over energy saver),
  orange on energy saver, and the bar ink otherwise.
- Removed the extra divider line below the "AI usage" header in the usage
  panel.
- Fixed the hidden system tray icons flyout closing prematurely when
  right-clicking a tray icon, and roughly halved its opening delay (with
  instant reveal when Windows animations are off) (#169).
- Detached the watchdog (`--guard`) from the dock's process tree and job object
  so ending Muelle from Task Manager still restores the Windows taskbar, and
  flushed cleared layered window styles on restore (#169).
- Prevented internal `muelle.exe` helper dialogs (such as Recycle Bin or file
  operations) from spawning a separate Muelle icon in the Dock (#170).

### Español

- Se añadió soporte para el idioma coreano en el Dock, la barra superior, el
  clima, la búsqueda y Ajustes (#172).
- Nueva opción «El clic muestra las ventanas» en Ajustes → Ventanas (#173).
  Viene activada, así que un clic en una app con varias ventanas sigue
  mostrándolas para elegir. Al desactivarla, el clic trae la app al frente con
  la última ventana que usaste delante, como el Dock de macOS. Con la app ya
  delante, cada clic pasa a su siguiente ventana en lugar de minimizarla.
- Se añadió el estilo de icono macOS para la barra superior en Ajustes → Barra
  superior → Estilo de icono, y las animaciones del icono y su menú ahora
  siguen directamente los efectos de animación de Windows.
- El visualizador de música ahora también se muestra en el estilo Burbuja de la
  isla, además del estilo Notch.
- Los colores del icono de batería en la barra superior ahora coinciden con
  Windows 11: verde al cargar, rojo en batería crítica (≤ 6 %, con prioridad
  sobre el ahorro de energía), naranja con ahorro de energía y el color del
  tema en uso normal.
- Se eliminó la línea separadora sobrante debajo del título «Uso de IA» en el
  panel de uso.
- Se corrigió el cierre prematuro del panel de iconos ocultos al hacer clic
  derecho en un icono, y se redujo aproximadamente a la mitad su tiempo de
  apertura (apertura inmediata si las animaciones de Windows están
  desactivadas) (#169).
- El guardián (`--guard`) ahora se lanza desacoplado del árbol de procesos y
  del Job Object del dock para que finalizar Muelle desde el Administrador de
  tareas siga restaurando la barra de tareas de Windows, aplicando además
  `SWP_FRAMECHANGED` al limpiar los estilos de ventana (#169).
- Los diálogos auxiliares internos de `muelle.exe` (como la Papelera o cuadros
  de archivos) ya no crean un icono fantasma de Muelle en el Dock (#170).

## [0.1.34]

### English

- New installations show window previews on hover only for apps with multiple
  windows by default. Existing saved choices are preserved.
- Replaced the Spectrum wallpaper with an autumn lake landscape.
- The divider after pinned apps is on by default, separating pinned apps from
  running apps that are not pinned.
- A clock in the Dock (#159): the time over a short date, in your regional
  format, beside the weather. It is off by default; turn it on in Settings →
  Dock. Drag the clock or the weather along the Dock to swap them; the order
  is kept. A click opens the calendar, as the menu bar's clock does.
- Control Panel windows such as Date and Time, Region or Mouse are each their
  own app in the Dock and the menu bar (#161), with their name and icon, as on
  the taskbar, instead of one "Windows host process (Rundll32)" for all.
- The menu bar clock now follows your Windows regional format's native
  month/day/weekday order (for example, `12月8日, 周二` in Simplified Chinese
  and `Tue, Dec 8` in US English) instead of a fixed day-before-month order
  (#165).

### Español

- Las instalaciones nuevas muestran por defecto vistas previas al pasar el
  puntero solo en apps con varias ventanas. Se conservan las preferencias guardadas.
- Se reemplazó el fondo Espectro por un paisaje otoñal junto a un lago.
- El separador tras las apps fijadas está activado por defecto y separa las
  apps fijadas de las que están abiertas pero no fijadas.
- Un reloj en el Dock (#159): la hora sobre una fecha corta, en tu formato
  regional, junto al clima. Viene desactivado; actívalo en Ajustes → Dock.
  Arrastra el reloj o el clima por el Dock para intercambiarlos; el orden se
  guarda. Un clic abre el calendario, como el reloj de la barra superior.
- Las ventanas del Panel de control, como Fecha y hora, Región o Mouse, son
  cada una su propia app en el Dock y en la barra superior (#161), con su
  nombre y su icono, como en la barra de tareas, en vez de un solo «Windows
  host process (Rundll32)» para todas.
- El reloj de la barra superior ahora sigue el orden nativo de mes, día y día
  de la semana de tu formato regional de Windows (por ejemplo, `12月8日, 周二`
  en chino simplificado y `Tue, Dec 8` en inglés de EE. UU.) en lugar de un
  orden fijo con el día antes del mes (#165).

## [0.1.33]

### English

- Separators can be added among pinned apps to sort them into sections
  (#152): right-click a pinned app or group → Add Separator After. Drag a
  separator to move it, like an app, and drag it out of the Dock or
  right-click it → Remove from Dock to remove it.
- Releases include an SBOM (CycloneDX) of the packages Muelle is built from,
  and the installer can be checked with
  `gh attestation verify Muelle-Setup.exe --repo crafter-station/Muelle`
  to confirm it was built by Muelle's release workflow from the tagged
  commit (#149).
- Settings → Dock → Distance from windows sets the space between the Dock and
  maximized windows (0–32 px, 8 by default). At 0, windows reach the Dock, as
  on macOS.

- Muelle has its own search window, opened with Alt+Space or the menu bar's
  search button: apps, Windows settings, files by name and by content, a
  calculator, web and keyword searches, and offline definitions once the
  dictionary is added. It follows the dock's theme and language, and Settings →
  Search configures it. Turn it off there to get Windows Search back. The search
  process gives its memory back a few seconds after its window closes.
- As in Spotlight, the search window completes what is typed with the selected
  result, narrows to apps, documents, folders or settings with chips or Ctrl+1
  to Ctrl+4, and shows quick keys: what to type to reach a result.
- Settings → Search → Search appearance sets the search window's theme (the
  dock's, Windows', light or dark), its glass effect, background opacity and
  corner roundness. Its glass is made like the dock's panels: in the light
  themes a bright, see-through glass like Spotlight's, in the others a darker
  glass that still lets the desktop's colours through; each theme has its own
  tint, and the selected result is highlighted without changing its text.
- The menu bar shows the Windows logo before the active app's name by default.
  Pressing it opens a menu like macOS's Apple menu: about this PC, settings,
  the Microsoft Store, recent apps, Force Quit, Task Manager, sleep, restart,
  shut down, lock and sign out. Whatever can lose unsaved work asks first. It
  works on the menu bar of every display.
- The icon and its menu move as they open and close. Settings → Menu bar can
  switch the Windows logo for a ring or a picture of your own (PNG, ICO, JPG or
  BMP; square, 32 to 1024 pixels, up to 1 MB), turn the menu or the movement
  off, or remove the icon.
- Menu-bar system panels receive the clicked display's origin (#145); new
  supported native flyouts are anchored there, while existing windows keep their
  position. New Muelle Settings windows open on the requesting display. Fixed
  early/stale anchoring and hidden-instance selection in the `^` flyout.

- Fixed weather remaining on “Checking weather…” after startup: the glass
  recovery timer shared the weather timer's ID and intercepted its updates.

- Settings → Dock → Apps shown can show running apps from all displays or only
  each Dock's own display (#142). Pins remain available everywhere; minimized
  windows, indicators and activation follow that scope without monitor polling.

- Glass recovery now renews the window's DWM host permission and backdrop on
  theme/power changes, with three bounded startup checks for cold-boot timing
  issues (#136). The selected theme is preserved during Windows' solid fallback.

- The hidden-icons flyout no longer slides up from the bottom of the screen
  before reaching the menu bar's arrow: it stays out of sight while Windows
  opens it and fades in right under the arrow, against the menu bar and on
  the display whose arrow was clicked. It no longer slides down when it
  closes either: it goes at once. The taskbar's "Show hidden icons"
  tooltip no longer shows at the bottom of the screen when it closes, nor its
  first icon's tooltip over the menu bar when it opens.
  The arrow that opens it now points down, toward where it opens (#148).
- Clicking an app with several windows shows them to pick from, as on the
  Windows taskbar, instead of bringing them all to the front. With one window,
  a click still brings it to the front or minimizes it.
- The Genie restore ends on a sharp window: its last frame, which stays up
  while the window repaints, now uses a full-resolution copy instead of the
  half-resolution one the animation flies (#138). The copy is compressed
  without loss, about 0.8 MB for a 1080p window.
- Window moves that arrive while the dock is busy, in bursts when the PC wakes,
  unlocks or changes displays, are no longer dropped. With Apps shown set to
  "From the Dock’s display", a window moved to another display then still
  leaves this dock, and muelle.log gets far fewer "el dock estaba ocupado"
  lines.
- The menu bar's app name is centred on the icon before it; it sat a little
  low.
- Settings → Windows → Window previews on hover chooses which apps open their
  window previews when the pointer rests on their icon: every app (as before),
  only apps with several windows, or never, so that hovering only magnifies
  the icon and names the app, as on macOS (#156). A click on an app with
  several windows still shows them to pick from.
- Settings shows the Start item as the dock draws it: the white Windows logo
  on a blue tile.

### Español

- Se pueden añadir separadores entre las apps fijadas para ordenarlas en
  secciones (#152): clic derecho en una app fijada o un grupo → Añadir
  separador después. Se mueven arrastrándolos, como una app, y se quitan
  sacándolos del Dock o con clic derecho → Quitar del Dock.
- Cada versión incluye un SBOM (CycloneDX) de los paquetes con los que se
  compila Muelle, y el instalador se puede comprobar con
  `gh attestation verify Muelle-Setup.exe --repo crafter-station/Muelle`
  para confirmar que lo compiló el flujo de publicación de Muelle desde el
  commit de la etiqueta (#149).
- Configuración → Dock → Distancia a las ventanas ajusta el espacio entre el Dock
  y las ventanas maximizadas (0–32 px, 8 por defecto). En 0, las ventanas llegan
  hasta el Dock, como en macOS.

- Muelle tiene su propia ventana de búsqueda, que se abre con Alt+Espacio o con
  el botón de búsqueda de la barra superior: aplicaciones, configuración de
  Windows, archivos por nombre y por contenido, calculadora, búsquedas web y por
  palabra clave, y definiciones sin conexión una vez añadido el diccionario.
  Sigue el tema y el idioma del dock, y se configura en Ajustes → Búsqueda;
  desactivarla devuelve la búsqueda de Windows. El proceso de búsqueda devuelve
  su memoria unos segundos después de cerrarse la ventana. Su cristal es como
  el de los paneles del dock: claro y translúcido como Spotlight en los temas
  claros, más oscuro pero dejando ver los colores del escritorio en los demás;
  cada tema tiene su tinte, y el resultado seleccionado se resalta sin cambiar
  su texto.
- La barra superior muestra por defecto el logotipo de Windows antes del nombre
  de la aplicación activa. Al pulsarlo se abre un menú como el menú Apple de
  macOS: acerca de este PC, configuración, Microsoft Store, aplicaciones
  recientes, forzar salida, Administrador de tareas, suspender, reiniciar,
  apagar, bloquear y cerrar sesión. Lo que puede perder trabajo sin guardar
  pregunta antes. Funciona en la barra superior de cada pantalla.
- El icono y su menú se mueven al abrirse y cerrarse. En Ajustes → Barra
  superior se puede cambiar el logotipo de Windows por un anillo o por una
  imagen propia (PNG, ICO, JPG o BMP; cuadrada, de 32 a 1024 píxeles, de hasta
  1 MB), desactivar el menú o el movimiento, o quitar el icono.
- Los paneles del sistema reciben la pantalla del clic en la barra superior
  (#145); los paneles nativos nuevos compatibles se colocan allí y las ventanas
  existentes conservan su posición. Ajustes de Muelle se abre en la pantalla de
  origen. Corregidos el anclaje anticipado y la selección de paneles ocultos de `^`.

- Corregido el clima atascado en «Consultando clima…» tras arrancar: el
  temporizador del cristal compartía el identificador del clima e interceptaba sus avisos.

- Ajustes → Dock → Apps que se muestran permite mostrar las apps de todas las pantallas
  o solo las de cada Dock (#142). Los anclajes siguen disponibles; las ventanas
  minimizadas, los indicadores y la activación respetan el filtro sin sondeo.

- La recuperación del cristal renueva el permiso de la ventana en DWM y el fondo
  al cambiar tema o energía, con tres comprobaciones acotadas al arrancar (#136).
  El tema elegido se conserva durante el modo opaco temporal de Windows.

- El panel de iconos ocultos ya no sube desde el pie de la pantalla antes de
  llegar a la flecha de la barra superior: queda oculto mientras Windows lo
  abre y aparece con un fundido justo bajo la flecha, pegado a la barra
  superior y en la pantalla cuya flecha se pulsó. Tampoco baja deslizándose
  al cerrarse: desaparece al instante. La ayuda "Mostrar iconos
  ocultos" de la barra de tareas ya no aparece al pie de la pantalla al
  cerrarlo, ni la de su primer icono sobre la barra superior al abrirlo.
  La flecha que lo abre ahora apunta hacia abajo, hacia donde se abre (#148).
- Al hacer clic en una app con varias ventanas se muestran para elegir una,
  como en la barra de tareas de Windows, en lugar de traerlas todas al frente.
  Con una sola ventana, el clic la sigue trayendo al frente o minimizándola.
- La restauración con efecto genio termina con la ventana nítida: su último
  fotograma, que se mantiene mientras la ventana se vuelve a dibujar, usa una
  copia a resolución completa en lugar de la de media resolución con la que
  vuela la animación (#138). La copia se guarda comprimida sin pérdida, unos
  0,8 MB para una ventana de 1080p.
- Los movimientos de ventanas que llegan mientras el dock está ocupado, en
  ráfagas al reanudar, desbloquear o cambiar de pantallas, ya no se descartan.
  Con Apps que se muestran en "De la pantalla del Dock", una ventana movida a
  otra pantalla sale de este dock, y muelle.log tiene muchas menos líneas "el
  dock estaba ocupado".
- El nombre de la aplicación en la barra superior queda centrado con el icono
  que lo precede; estaba un poco más bajo.
- Ajustes → Ventanas → Vistas previas al pasar el puntero elige qué apps abren
  las vistas previas de sus ventanas cuando el puntero se detiene en su icono:
  todas (como hasta ahora), solo las que tienen varias ventanas, o ninguna, de
  modo que pasar el puntero solo amplía el icono y muestra el nombre de la app,
  como en macOS (#156). Un clic en una app con varias ventanas sigue
  mostrándolas para elegir.
- Ajustes muestra el elemento Inicio como lo dibuja el dock: el logotipo
  blanco de Windows sobre un cuadro azul.

## [0.1.32]

### English

- The optional menu bar music visualizer now follows real output levels
  instead of a repeating animation. One shared reader samples at most 20
  times per second and stops when paused, hidden, muted or Windows animations
  are disabled. It reads output levels without capturing audio samples.

- The music notch adjusts its width to the track title, and the optional
  visualizer adds four animated bars beside it.

- New Settings → Dock → *Follow the focused window*, off by default. With
  multiple displays, the menu bar appears only on the display of the window
  you are using. A Dock that hides automatically or intelligently moves there;
  an always-visible Dock stays put.

- The Dock can optionally appear on every display, with independent hover and
  full-screen behavior on each one.

- Folders opened from the Dock now use the default file manager configured in
  Windows. If a replacement is installed, the File Explorer pin opens This PC
  with it; otherwise, behavior stays the same. “Show in folder” still uses
  File Explorer.

- The hidden-icons flyout stays under the menu bar's arrow when its icons
  change while it is open. Quitting an app from its tray menu took the flyout
  to the bottom of the screen, where the taskbar would be.
- New Settings → Dock → *Follow the focused window*, off by default: with more
  than one display, the menu bar shows only on the display of the window you
  are working in, and a Dock that hides automatically or intelligently moves
  there. The other displays give the menu bar's strip to their windows, which
  maximize to the full height. An always-visible Dock stays put, so its own
  reserved space does not move at every switch.
- New Settings → Dock → *Divider after pinned apps*, off by default: a
  divider sets running apps that are not pinned apart from pinned ones.

### Español

- El visualizador de música opcional sigue el nivel real de salida, en lugar
  de una animación repetitiva. Un único lector consulta como máximo 20 veces/s
  y se detiene en pausa, oculto, silenciado o sin animaciones de Windows. Lee
  la mezcla de la salida predeterminada, sin capturar muestras de audio.
- El panel de iconos ocultos se queda bajo la flecha de la barra superior
  aunque cambien sus iconos con él abierto. Al salir de una app desde su menú
  de bandeja, el panel bajaba al pie de la pantalla, donde iría la barra de
  tareas.
- Nuevo Ajustes → Dock → *Seguir a la ventana activa*, desactivado por
  defecto: con más de una pantalla, la barra superior solo aparece en la de la
  ventana en la que trabajas, y un Dock que se oculta de forma automática o
  inteligente se mueve allí. Las demás pantallas ceden la franja de la barra
  a sus ventanas, que se maximizan a toda la altura. Un Dock siempre visible
  se queda donde está, para no mover su espacio reservado en cada cambio.
- Nuevo Ajustes → Dock → *Separador tras las apps fijadas*, desactivado por
  defecto: un separador aparta las apps abiertas que no están fijadas de las
  fijadas.

## [0.1.31]

### English

- A hidden Dock now comes out while an app asks for attention (a new message,
  for example), so its bounce and badge can be seen, and hides again when the
  bounce ends (#120). Not over full-screen apps or during Alt+Tab.

- The menu bar no longer scans every running process on the UI thread each
  time it refreshes to find which AI clients are open: a worker does it, at
  most every 3 seconds. Each scan took 8-23 ms and ran several times per window
  event, and minimizing a window no longer redraws the menu bar (#120).

- Moving the Dock to a display with another scale no longer logs "the dock was
  busy" lines: those were Windows reporting the Dock's own move, which already
  handles the new display. The weather popup now closes with that move (#120).

- The genie no longer jumps when it starts: the stand-in of a minimizing window
  now sits exactly where the window was, without its invisible borders. A
  maximized window (File Explorer most of all) showed it a few pixels off and
  larger for a frame. Opening it again,
  the last frame of the genie now stays until the window has painted, instead
  of showing it blank for a frame (#120).

- Right-clicking a menu bar tray icon now hands the app the temporary foreground
  permission needed to open its menu (#122). Electron apps could receive the
  callback successfully but refuse to show the menu. The real-input regression
  checks an actual menu in a separate process, not just delivery of the callback.

- Wallpaper previews fill four independent masonry columns, avoiding repeated
  aligned rows without adding resize observers or background work.
- Accessory battery now reads the Compx 2.4 GHz receiver of the Redragon M916
  PRO 1K mouse (3554:F5D5), using read-only link and battery queries.

### Español

- El Dock oculto sale mientras una app pide atención (un mensaje nuevo, por
  ejemplo), para que se vean su rebote y su insignia, y vuelve a ocultarse al
  terminar el rebote (#120). No sale sobre apps a pantalla completa ni durante
  Alt+Tab.

- La barra superior ya no recorre todos los procesos en el hilo de la interfaz
  en cada actualización para saber qué clientes de IA están abiertos: lo hace un
  hilo aparte, como mucho cada 3 segundos. Cada recorrido tardaba 8-23 ms y se
  repetía varias veces por evento de ventana. Además, minimizar una ventana ya
  no redibuja la barra superior (#120).

- Llevar el Dock a una pantalla con otra escala ya no escribe líneas de «el dock
  estaba ocupado» en el registro: eran avisos de Windows por el propio
  movimiento del Dock, que ya atiende la pantalla nueva. El popup del clima se
  cierra con ese movimiento (#120).

- El efecto genio ya no da un salto al empezar: la copia de la ventana que se
  minimiza queda exactamente donde estaba, sin sus bordes invisibles. Con una
  ventana maximizada (sobre todo el Explorador de archivos) aparecía unos
  píxeles desplazada y más grande durante un fotograma. Al volver a abrirla, el
  último fotograma del genio espera
  a que la ventana se pinte, en vez de dejarla ver en blanco un instante (#120).

- El clic derecho en un icono de la bandeja cede a la app el permiso temporal
  para abrir su menú (#122). Las apps Electron podían recibir el aviso sin
  mostrarlo. La prueba con un clic real comprueba que se abre un menú en otro
  proceso, además de comprobar que llega el aviso.

- Los fondos se reparten en cuatro columnas masonry independientes, evitando
  filas repetidas sin añadir observadores de tamaño ni trabajo en segundo plano.
- La batería de accesorios ahora lee el receptor Compx 2.4 GHz del ratón
  Redragon M916 PRO 1K (3554:F5D5), con consultas de solo lectura de enlace y batería.

## [0.1.30]

### English

- The empty Dock context menu can now open Windows Settings, alongside Task
  Manager and Taskbar settings.

- All seven pet previews in Settings now walk, blink, hop, lift weights and change expression,
  with a different routine for each character. They use the Dock's own artwork,
  including its hand-aligned lifting rig, pause outside the visible area and respect reduced motion.

- Fixed Muelle closing by itself every few minutes or hours with a heap
  corruption error (0xC0000374, issue #114). Every crash happened inside
  Windows' UI Automation, while it delivered a property change of a taskbar
  icon to Muelle. Muelle no longer subscribes to those changes: the menu bar's
  tray icons still follow icons being added, removed, hidden or changed,
  through the taskbar's structure changes and Windows' icon settings.

- The menu bar shows an airplane instead of the no-internet icon while airplane
  mode is on (issue #111). It follows Windows automatically, on Windows 10 and
  11: Windows reports the change, nothing is polled. Turning Wi-Fi back on in
  airplane mode shows the Wi-Fi connection, as Windows does.

- Pointer handoff between the Dock and menu bar releases leftover Dock capture
  when no press or drag is active (#109). Primary and secondary bar clicks no
  longer implicitly activate their persistent windows. Active gestures and the
  music popup's explicit keyboard focus keep their existing behavior.

- Dropping drive roots or folders ending in a backslash onto an app preserves
  separate file arguments (issue #106). Browser profiles and recent items share
  Windows argument escaping; Show in Explorer uses the native selection API.

- Settings can save again when `config.json` became unreadable (issue #98).
  An empty, zero-filled or otherwise broken file made every save fail, so no
  setting could change. The broken file is now kept as `config.json.corrupt`
  and the save starts from the defaults. A byte order mark (added by older
  Notepad and PowerShell 5.1) no longer makes a valid file unreadable, and
  saves reach the disk before replacing the file, so a power cut cannot leave
  it empty. The error details no longer mix Spanish into other languages: they
  are in English, like the Windows messages they include.

- Windows 10 shows the laptop battery percentage in the menu bar automatically
  (issue #112). Windows 11 keeps following its native percentage preference.
  No new Settings switch or battery polling is added.

- Dock icons show the progress bars apps put on their taskbar button: a
  download in a browser, a copy in Explorer, an installer. The bar runs along
  the bottom of the icon, green while working, yellow when paused and red on
  an error; a bar with no known amount pulses. As with overlay icons, an app
  that was already running when the Dock started shows its bar after it is
  restarted.

- Claude's usage now shows with only Claude Desktop signed in (issue #101).
  Current Desktop versions write their log to `%LOCALAPPDATA%\Claude\logs`,
  outside their data folder, so the reader never found the account and showed
  `—`. Claude Code and Desktop remain one Claude indicator: Code's reading
  first, Desktop's recent local reading otherwise.

- Hovering a window's preview briefly shows a live, full-size stand-in at its
  screen position, including minimized windows. Leaving the card, Escape or a
  selection removes it. DWM maintains the content; the original window keeps
  its focus, placement and minimized state, with no capture loop or extra timer.

- Next and Previous on a YouTube or browser video keep the music popup open.
  The browser drops its media session for a second or two while the next
  video loads; the menu bar now keeps showing the last track for up to
  4 seconds instead of closing the popup and emptying the bar.

- Appearance's wallpaper gallery offers an opt-in automatic rotation switch
  and a 1–10 minute interval selector. Windows schedules changes even with Muelle closed,
  using verified originals downloaded once. Disabling keeps the visible image;
  selecting a still image stops rotation. No background polling is added.
  Preparation now reports verified-image progress; retry resumes the failed
  operation from cache. Preview-read failures no longer misreport activation,
  and Windows state verification tolerates a brief transition. New timing
  defaults to 4 minutes; existing Windows preferences are preserved.

- A Dock that stays frozen is now replaced: after about 20 seconds the
  Windows taskbar comes back as before, and after about a minute the frozen
  Dock is closed and a new one starts. A frozen Dock kept its windows on top
  and its mouse hook, which could make the mouse lag. A replacement that
  freezes again within 10 minutes is closed without restarting, and a Dock
  paused in a debugger is never closed.

- Clicks or animation ends discarded while the Dock was busy are now written
  to muelle.log with a running count, instead of only to a console a release
  build doesn't have.

- Russian now works everywhere: choosing Русский in Settings no longer falls
  back to the Windows language, and the Dock, menu bar and weather are
  translated. Windows set to Russian selects it automatically. A test now
  checks that every language Settings offers is known to the Dock.

- AI usage no longer stops refreshing for good if its helper process hangs:
  the helper is stopped after 60 seconds and the next refresh runs as usual.

- At startup the Dock checks whether each pinned app still exists once
  instead of twice.

- Settings writes errors it recovers from quietly to muelle.log, so bug
  reports include them.

- The code-signing guide referenced by the release and WinGet workflows is
  now in the repository as CODE-SIGNING.md.

- Alt+Tab hides and pauses the persistent mascot, then resumes the same pose,
  animations and remaining action time. Menu-bar layout changes preserve its
  position wherever it fits; otherwise its path is constrained to the free
  space. With no room it waits hidden, without polling or a running action timer.

### Español

- El menú contextual del espacio vacío del Dock ahora puede abrir Ajustes de
  Windows, además del Administrador de tareas y la configuración de la barra
  de tareas.

- Las siete mascotas de Ajustes ahora caminan, parpadean, saltan, levantan pesas y cambian de
  expresión, cada una con su propia rutina. Usan los dibujos del Dock, se pausan
  fuera del área visible y respetan la opción de reducir movimiento. Las pesas
  usan la misma animación del Dock, con las manos alineadas sobre la barra.

- Se corrigió que Muelle se cerrara solo cada pocos minutos u horas con un
  error de corrupción del heap (0xC0000374, issue #114). Todos los cierres
  ocurrían dentro de UI Automation de Windows, mientras entregaba a Muelle un
  cambio de propiedad de un icono de la barra de tareas. Muelle ya no se
  suscribe a esos cambios: los iconos de la bandeja en la barra superior
  siguen reflejando los que se añaden, quitan, ocultan o cambian, a través de
  los cambios de estructura de la barra de tareas y de los ajustes de iconos
  de Windows.

- La barra superior muestra un avión en lugar del icono de sin internet mientras
  el modo avión está activado (issue #111). Sigue a Windows automáticamente, en
  Windows 10 y 11: Windows avisa del cambio, no se consulta periódicamente. Si
  se vuelve a encender el Wi-Fi en modo avión, se muestra la conexión Wi-Fi,
  como hace Windows.

- Al pasar del Dock a la barra superior, se libera una captura pendiente si ya
  no hay pulsación ni arrastre activo (#109). Los clics en la barra principal y
  sus copias no activan sus ventanas persistentes. Se conservan los gestos
  activos y el foco de teclado que solicita el popup de música.

- Arrastrar raíces de unidades o carpetas terminadas en barra invertida a una
  app conserva los argumentos separados (issue #106). Los perfiles y elementos
  recientes comparten el escape; Mostrar en el Explorador usa la API nativa.

- Ajustes vuelve a poder guardar cuando `config.json` quedó ilegible (issue
  #98). Un archivo vacío, lleno de ceros o dañado hacía fallar todos los
  guardados, así que ningún ajuste se podía cambiar. Ahora el archivo dañado
  se conserva como `config.json.corrupt` y el guardado parte de los valores
  por defecto. Una marca BOM (la añaden el Bloc de notas antiguo y PowerShell
  5.1) ya no impide leer un archivo válido, y cada guardado llega al disco
  antes de reemplazar el archivo, así que un apagón no puede dejarlo vacío.
  Los detalles del error ya no mezclan español con otros idiomas: están en
  inglés, como los mensajes de Windows que incluyen.

- Windows 10 muestra automáticamente el porcentaje de batería del portátil
  en la barra superior (issue #112). Windows 11 conserva su preferencia nativa.
  No se añaden interruptores ni consultas periódicas de batería.

- Los iconos del Dock muestran las barras de progreso que las apps ponen en
  su botón de la barra de tareas: una descarga en el navegador, una copia en
  el Explorador, un instalador. La barra recorre la parte baja del icono,
  verde mientras avanza, amarilla en pausa y roja ante un error; una barra
  sin cantidad conocida late. Como con los iconos superpuestos, una app que
  ya estaba abierta cuando arrancó el Dock muestra su barra al reiniciarla.

- El uso de Claude ya se muestra con solo Claude Desktop (issue #101). Las
  versiones actuales de Desktop escriben su registro en
  `%LOCALAPPDATA%\Claude\logs`, fuera de su carpeta de datos, y el lector no
  encontraba la cuenta y mostraba `—`. Claude Code y Desktop siguen siendo un
  solo indicador de Claude: primero la lectura de Code y, si no hay, la lectura
  local reciente de Desktop.

- Al pasar por una miniatura se muestra brevemente la ventana a tamaño real,
  también si está minimizada. Salir, pulsar Escape o seleccionar la retira.
  DWM mantiene el contenido; la ventana original conserva su foco, posición
  y estado, sin capturas periódicas ni temporizadores adicionales.

- Siguiente y Anterior en un vídeo de YouTube o del navegador ya no cierran
  la ventana de música. El navegador cierra su sesión multimedia uno o dos
  segundos mientras carga el siguiente vídeo; la barra superior ahora sigue
  mostrando la última canción hasta 4 segundos en vez de cerrar la ventana y
  vaciarse.

- La galería de Apariencia incluye cambio automático opcional cada 1–10 minutos.
  Windows alterna los originales verificados descargados una vez, incluso con
  Muelle cerrado. Apagarlo conserva la imagen visible; elegir un fondo fijo
  detiene la rotación. No se añaden consultas periódicas.
  La preparación muestra el progreso de imágenes verificadas y Reintentar
  reanuda la operación desde la caché. Un fallo al leer la previsualización ya
  no se confunde con un fallo de activación; la comprobación de Windows admite
  una transición breve. El intervalo predeterminado es de 4 minutos; se conserva
  el intervalo que el usuario ya haya elegido en Windows.

- Un Dock que se queda congelado ahora se reemplaza: a los 20 segundos vuelve
  la barra de tareas de Windows, como antes, y al minuto se cierra el Dock
  congelado y se inicia uno nuevo. Un Dock congelado mantenía sus ventanas
  encima y su gancho del ratón, que podía ralentizar el puntero. Un reemplazo
  que se congela otra vez antes de 10 minutos se cierra sin reiniciarse, y un
  Dock detenido en un depurador nunca se cierra.

- Los clics o finales de animación descartados mientras el Dock estaba ocupado
  se anotan en muelle.log con un recuento, no solo en una consola que la
  versión publicada no tiene.

- El ruso funciona en todas partes: elegir Русский en Ajustes ya no vuelve al
  idioma de Windows, y el Dock, la barra superior y el tiempo están
  traducidos. Con Windows en ruso se elige automáticamente. Una prueba
  comprueba que el Dock conoce cada idioma que ofrece Ajustes.

- El uso de IA ya no deja de actualizarse para siempre si su proceso auxiliar
  se cuelga: se detiene a los 60 segundos y la siguiente actualización sigue.

- Al iniciar, el Dock comprueba una sola vez, no dos, si cada app anclada
  sigue instalada.

- Ajustes anota en muelle.log los errores de los que se recupera sin avisar,
  para que los informes de errores los incluyan.

- La guía de firma de código que citan los flujos de publicación y WinGet
  está ahora en el repositorio como CODE-SIGNING.md.

- Alt+Tab oculta y pausa la mascota permanente; después retoma la misma pose,
  animaciones y tiempo restante. Los cambios de espacio de la barra conservan
  su posición siempre que quepa y limitan el recorrido cuando sea necesario.
  Sin espacio espera oculta, sin sondeos ni temporizador de acciones activo.

## [0.1.29]

### English

- AI usage no longer draws an empty quota ring when no quota is available.
  Claude can fall back to Desktop's local quota history when the account and
  organization match and the observation is at most 20 minutes old. Both sources
  appear as Claude with the available session and weekly limits. No Desktop
  credentials are decrypted, no extra requests are sent, and reset times are
  never guessed.

- Fixed the Dock sometimes crashing at sign-in and never appearing, leaving
  the Windows taskbar. Worker threads leaving COM's multithreaded apartment
  could make Windows unload dcomp.dll while the Dock's compositor was still
  being created on another thread. The apartment now stays alive for the
  whole process, as Microsoft recommends.

- Faster start at sign-in: the Dock no longer waits for its watchdog to launch
  (antivirus held that launch 1.6 s on the critical path), and the menu bar
  starts after the Dock's first frame, since it waits on Explorer for 2-5 s
  while Windows signs in. The Windows taskbar is still hidden only once the
  watchdog is watching. Windows' own input, Start and Search hosts no longer
  count as a full-screen app; their empty screen-sized window hid the Dock for
  12 s after sign-in. The log now notes how long Windows took to run Muelle
  and which program was in front when the Dock hid.

- Weather temperatures can be displayed in Celsius or Fahrenheit from
  Settings → Dock → Weather. The choice applies to the card, popup, hourly/daily
  forecasts and feels-like values with either provider. Switching units reuses
  cached data and preserves the selected forecast without another request.

- Activating or launching an app from the Dock dismisses an active Windows
  shell panel first, so Quick Settings no longer keeps focus over the app.
  The wait for panel dismissal stays off the Dock's activation thread.

- Settings retries brief Windows file-replacement blocks and keeps the previous
  config intact on persistent failures. The save warning offers error details
  and a retry action. Dock sliders publish the latest choice during a drag,
  without reconfiguring the menu bar for each size or spacing step (#98).

- Graphics initialization keeps Direct3D/Direct2D thread protection when sharing
  devices with Windows Composition. Startup phase/error diagnostics and watchdog
  exit codes help investigate native crashes; release PDBs are archived separately
  from the installer. This hardens startup without claiming a confirmed cause for
  the intermittent access violation reported in #100.

- Santa's cap has a connected folded tip and pompom, shared by the Dock and
  Settings preview. Every Dock mascot can do three weightlifting repetitions
  with coordinated arms, grounded feet and all-white weights.
  Shoulder anchors, grips and lift heights fit each character; the bar stays
  below faces and beards, without duplicated hands or plates below the feet.
  Menu-bar visits include the same exercise, sized to the bar with room for plates.
  The compositor runs the animation; interruptions and reduced motion clear it.

- Alt+Tab keeps the weather tile visible with the Dock instead of leaving an
  empty slot. Forecast demand pauses during switching, and queued weather input
  cannot take over the switcher's hover or open another panel over it. Closing
  the switcher resumes refreshes even when no selected app redraws the Dock.

- Window previews stay open when crossing a neighboring Dock icon and update
  in place when sessions open or close. Card changes cancel stale clicks so a
  different terminal or PuTTY session cannot be selected or closed by mistake.

- Santa joins the pixel-art mascots with a red cap and suit, ivory beard,
  waving hand and gold buckle. It shares all event actions and companion walks,
  and is enabled/selected by default for new configurations. Existing character
  and visibility choices are preserved; Settings previews match the Dock sprite.

- Weather automatically falls back to MET Norway during temporary Open-Meteo
  failures, with independent provider cooldowns, a bounded persistent cache and
  conditional requests. No API key, parallel requests or extra background timer.
  Manual city lookups retain their time zone; unavailable backup fields remain
  absent instead of being estimated. Weather source credits and privacy are updated.

### Español

- Uso de IA ya no dibuja un anillo de cuota vacío cuando no hay datos.
  Claude puede usar como respaldo el historial local de Desktop si coinciden
  cuenta y organización y la muestra no supera los 20 minutos. Ambas fuentes
  aparecen como Claude con sus límites de sesión y semana. No se descifran
  credenciales de Desktop, no se añaden peticiones ni se inventan horas de reinicio.

- Corregido el Dock que a veces fallaba al iniciar sesión y no llegaba a
  aparecer, dejando la barra de Windows. Los hilos auxiliares que salían del
  apartamento COM multihilo podían hacer que Windows descargara dcomp.dll
  mientras el compositor del Dock se creaba en otro hilo. Ahora ese
  apartamento se mantiene vivo todo el proceso, como recomienda Microsoft.

- Arranque más rápido al iniciar sesión: el Dock ya no espera a que se lance
  su proceso guardián (el antivirus retenía ese lanzamiento 1,6 s en el camino
  crítico), y la barra superior arranca tras el primer fotograma del Dock,
  porque espera a Explorer 2-5 s mientras Windows inicia la sesión. La barra
  de Windows sigue ocultándose solo cuando el guardián ya vigila. Los procesos
  de Windows de entrada de texto, Inicio y Búsqueda ya no cuentan como app a
  pantalla completa; su ventana vacía del tamaño de la pantalla ocultaba el
  Dock 12 s tras iniciar sesión. El registro anota ahora cuánto tardó Windows
  en ejecutar Muelle y qué programa estaba al frente cuando el Dock se ocultó.

- El clima permite elegir Celsius o Fahrenheit en Ajustes → Dock → Clima.
  La unidad se aplica a la tarjeta, popup, horas, días y sensación térmica con
  ambos proveedores. Cambiarla reutiliza la caché y conserva la selección del
  pronóstico sin realizar otra consulta.

- Al activar o abrir una app desde el Dock, primero se cierra el panel activo
  del shell de Windows, para que Ajustes rápidos no retenga el foco sobre la app.
  La espera de cierre no bloquea el hilo de activación del Dock.

- Ajustes reintenta bloqueos breves de Windows al reemplazar la configuración
  y conserva el archivo anterior si el error persiste. El aviso permite ver la
  causa y reintentar. Los deslizadores aplican el último valor durante el arrastre,
  sin reconfigurar la barra superior en cada cambio de tamaño o separación (#98).

- La inicialización gráfica conserva la protección entre hilos de Direct3D y
  Direct2D al compartir dispositivos con el compositor. Nuevas trazas de inicio,
  códigos de salida y símbolos PDB separados del instalador facilitan investigar
  cierres nativos. Se refuerza el arranque sin atribuir todavía una causa confirmada
  a la violación de acceso intermitente de #100.

- El gorro de Papá Noel une el pliegue con el pompón en el Dock y en Ajustes.
  Todas las mascotas pueden hacer tres levantamientos, con brazos coordinados,
  pies apoyados y pesas completamente blancas. La animación usa el compositor
  y se detiene al interrumpirse o desactivar las animaciones.
  Los hombros, agarres y alturas se ajustan a cada personaje: la barra queda bajo
  la cara y la barba, sin manos duplicadas ni discos por debajo de los pies.
  Las visitas a la barra superior incluyen el ejercicio, adaptado a su tamaño
  y con espacio para los discos.

- Alt+Tab conserva la tarjeta del clima junto al Dock, sin dejar un hueco vacío.
  Pausa las consultas durante el cambio y evita que eventos pendientes del clima
  alteren la selección o abran otro panel sobre el selector de ventanas. Al salir,
  reanuda las actualizaciones aunque ninguna selección redibuje el Dock.

- Las previsualizaciones siguen abiertas al cruzar un icono vecino del Dock y
  se actualizan al abrir o cerrar sesiones. Los cambios de tarjetas cancelan
  clics pendientes para evitar seleccionar o cerrar otra sesión por error.

- Papá Noel se incorpora a las mascotas pixel art con gorro y traje rojo, barba
  blanca, mano que saluda y hebilla dorada. Comparte los eventos y paseos de las
  demás mascotas y queda activo/seleccionado por defecto en configuraciones nuevas.
  Conserva las elecciones guardadas; la preview de Ajustes usa el dibujo del Dock.

- El clima usa MET Norway como respaldo ante fallos temporales de Open-Meteo,
  con pausas por proveedor, caché persistente acotada y consultas condicionales.
  Sin API key, peticiones paralelas ni temporizadores adicionales. Las ciudades
  elegidas conservan su zona horaria; los campos ausentes del respaldo no se
  inventan. Se actualizan los créditos y la política de privacidad.

## [0.1.28]

### English

- The media panel follows the player that most recently starts playback. Paused
  apps do not take over, and header arrows select another player without changing
  playback. Transport and seeking stay scoped to the displayed session.

- Custom popups use Windows' native blurred backdrop with a single translucent
  tint, without an additional luminosity effect that makes them appear opaque.
  Weather, media, AI usage, volume, context menus, groups and window previews share
  the material; Frosted, Clear and Liquid Glass retain their differences and the
  owner's light/dark palette. No extra shaders, captures or timers; disabled
  transparency and energy saver keep the solid fallback.

- Dock preferences add a 0–32 px screen-edge distance (8 px by default),
  a fixed-display selector and a 24 px minimum icon size. Automatic display
  behavior remains the default. A disconnected chosen display temporarily uses
  the primary one without forgetting the preference; reconnects follow Windows
  display events. Gap-aware input and hiding keep the edge-to-Dock path usable.

- Enabled-by-default weather completes location setup from foreground Settings.
  An unconfigured Dock card opens its location controls directly, including when
  Settings is already open. Initial focus failures retry on real focus, never
  after denied consent. No weather requests or network watcher before a location
  is available; existing disabled preferences and manual cities are preserved.

- Settings previews use the current Windows wallpaper, including its local cached
  image when the original file was removed. Returning to Settings refreshes the
  preview without polling, and pending reads cannot undo a newly selected wallpaper.
- The website changelog handles Windows line endings and keeps prepared release
  notes hidden until GitHub confirms publication.

### Español

- El panel multimedia sigue al reproductor que empieza a sonar más recientemente.
  Las apps pausadas no lo reemplazan; las flechas de la cabecera permiten elegir
  otro sin cambiar la reproducción. Los controles actúan solo sobre el mostrado.

- Los popups usan el fondo desenfocado nativo de Windows con un único tinte
  translúcido, sin el efecto adicional de luminosidad que los hacía parecer opacos.
  Clima, multimedia, IA, volumen, menús, grupos y previews comparten el material;
  Esmerilado, Transparente y Liquid Glass conservan sus diferencias y la paleta de
  su superficie de origen. Sin shaders, capturas ni temporizadores adicionales;
  sin transparencia o con ahorro de energía se mantiene la alternativa sólida.

- Ajustes del Dock incorpora distancia al borde de 0–32 px (8 px por defecto),
  elección de pantalla fija y tamaño mínimo de iconos de 24 px. Conserva la
  pantalla automática por defecto; si la elegida se desconecta, usa la principal
  sin olvidar la preferencia. Responde a eventos de Windows al reconectarla y
  mantiene el recorrido de hover y ocultación al cambiar la distancia al borde.

- El clima activo por defecto completa su ubicación desde Ajustes en primer plano.
  La tarjeta sin configurar abre directamente ese apartado, incluso con Ajustes
  ya abierto. Recupera fallos iniciales de foco al activarse la ventana, sin repetir
  permisos denegados. Sin consultas ni observador de red hasta tener ubicación;
  conserva las preferencias desactivadas y las ciudades manuales.

- Las previews de Ajustes usan el fondo actual de Windows, incluida su copia local
  cuando el original fue eliminado. Al volver a Ajustes se actualizan sin sondeos,
  y una lectura pendiente no reemplaza un fondo recién elegido.
- El changelog de la web interpreta los saltos de línea de Windows y oculta notas
  de versiones preparadas hasta confirmar su publicación en GitHub.

## [0.1.27]

### English

- Signing configurations require a shared product version supplied by CI; mismatched
  product/version metadata is rejected before upload. The installer displays a privacy
  notice and offers a first-install opt-out of automatic update checks and AI usage,
  preserving existing settings. Public policies describe weather, city lookup and
  wallpaper downloads. Production signing still requires SignPath activation.

- Windows-visible tray icons appear beside Muelle’s caret and keep their native
  left/right-click actions. Windows controls visibility; no extra setting.
  The caret keeps its overflow popup without revealing the Windows taskbar.
  Background event handling and shared snapshots avoid periodic tray polling.

- AI quota errors no longer mistake forbidden Claude requests or temporarily
  locked credential files for logout. Gemini honors GEMINI_CLI_HOME and valid
  near-expiry tokens; Antigravity keeps its own source and clears incompatible
  cached quotas. Client-specific guidance is translated into all eight languages.

- Hidden Dock recovery also watches the screen edge on single-monitor setups,
  so a covered input strip can recover without changing desktop focus. Reuses
  the shared observer; Always visible stops it when no menu bar needs it.

- Settings shows more and says less. What the menu bar can show is a grid
  of tiles, each a picture of it in the bar (the music island, AI usage
  rings, a mouse and headphones with their charge, CPU, memory and network
  speed, the bell, two displays) that lights up when on. The Dock's and the
  menu bar's visibility are three pictures (always there, revealed at the
  edge, stepping aside from a maximized window), and the Dock's fixed items
  are their icons. The notch and bubble pictures show a real menu bar, with
  the notch hanging from it and the bubbles inside it. Explanations moved to
  tooltips.

- The always-visible mascot is livelier: turned on, it says hello at once
  with a double hop; on the Dock it walks further, hops, blinks and smiles
  between shorter rests. Now and then it hops off and walks inside the menu
  bar, smaller, in its free stretch, then comes back; with the Dock hidden by
  a window, it still visits the bar. Only while the bar shows (automatic and
  intelligent hiding respected) and with animations on; one timer between
  acts, no polling. In the bar every character stands as tall (the crab,
  the cat and the mochi were smaller). Hovering it makes it smile and hop;
  clicking it, a loving face and two hops; it never takes the focus. Always
  visible is now on by default.

- Weather icons redrawn as the Weather apps show them: a glowing sun with
  a warm gradient, soft clouds with depth, a crescent moon with stars, bright
  rain, snowflakes, a lightning bolt and fog bands. The same 40 x 40
  illustrations in the Dock and the forecast, drawn once per update.

- Weather can be turned off from its Dock context menu; saves only that
  preference and stops its watchers/updates. Window previews are more compact,
  with titles above the thumbnail and a close button at the right on hover.
  Closing a window preserves the popup's monitor and paging width.

- Registered Chrome web apps keep their own Dock identity when their shortcut
  uses chrome.exe. Existing name/icon, pinning and launch handling are reused.
  Late browser identities reconcile the Dock on activation without new polling.

- The weather end of the Dock now reveals it in automatic and intelligent
  hiding modes, including during a slide. Moving between icons and the weather
  card keeps it open without magnifying the card or starting extra queries.

- Restoring a maximized app from its Dock icon places the genie overlay behind
  the Dock before showing it, removing its temporary placement above the Dock.
  No extra delays or timers.

- Dismiss residual native Start/taskbar tooltips when entering the Dock after
  minimizing the last app. Hidden-taskbar focus recovery also recognizes its
  internal controls and ignores stale events after another app takes focus.
  Other apps' tooltips and notification-area flyouts remain untouched; no polling.

- Weather popup headers now follow the selected hourly forecast, with a
  matching icon, temperature, wind and feels-like value. Click an hour to
  inspect it; Today starts with current conditions. Daily weather codes are
  used only for daily summary rows. No extra requests when changing hours.

- Weather no longer disappears and leaves an empty Dock slot when a window
  preview or app group opens, or while dragging Dock icons or files. Reuses the
  existing card while forecast requests remain paused during these interactions.

- Automatic weather location now shows its detected city in Settings, the Dock
  and the forecast popup. Resolves once after a fresh Windows fix, caches the
  name and keeps manual cities separate. Removed the saved-location helper
  text and the data-credit row from weather preferences; source credits remain
  in the project documentation and existing weather context menu.

- Fixed the weather card shifting and opening an empty gap on hover: its
  reserved space now stays rigid during icon magnification. Select a forecast
  day to view its hours, daily temperature range and sunrise/sunset. Hour paging reuses the same bounded five-day cache, with no
  extra requests or timers; Today keeps the current observation.

- Weather uses automatic Windows location by default, with an optional saved
  city in Settings → Dock → Weather. City search runs only on submission, with
  bounded requests and stale-result protection. The forecast popup removes its
  close button and footer actions; outside click and Escape still close it.
  Provider attribution stays in Settings.

- Weather explicitly releases its private Composition targets, brushes and
  drawing surfaces when closing/updating, and keeps pixel size stable during
  fractional motion to avoid redundant rasterization. Coalesced idle maintenance
  submits deferred drawing releases, preventing memory growth on repeated opens
  without a GPU wait or per-frame flush.
- Weather recovers after sleep, clock changes and temporary visual/network
  subscription failures, retaining backoff and one request at a time. Stable
  deadlines avoid rearming timers during animation. High contrast/screen-reader
  users get a native textual forecast. Failure diagnostics omit location, URLs and response content.

- Optional blue weather card inside the Dock, with current conditions,
  temperature and static sun/cloud illustrations. Reserves its own space,
  follows magnification and hiding, and adapts to a side Dock. Settings requests
  an approximate Windows location with consent; no continuous tracking.
  Refreshes every 30 min (60 in energy saver)
  while visible, with caching and bounded workers. Clicking opens a themed
  forecast popup with up to six hourly columns, five days, rain chance, wind
  and sunrise/sunset. Supports outside-click, Escape and keyboard controls;
  opening reuses cached data without forcing a request or starting UI polling.

- Optional persistent mascot for all six characters: rests on the visible Dock,
  blinks and takes short walks between events. Yields to Dock interactions and
  full-screen apps, pauses on lock, and stays static in energy saver/reduced
  motion. Cached poses and sparse timers replace continuous idle polling.

- Dock context menus now inherit the full Dock material, and the language menu
  inherits the menu bar's appearance. Window previews already follow the Dock;
  open groups now dismiss when their material or display context changes.
  Native folder submenus and accessibility fallbacks keep Windows' rendering.

- Music, AI-usage and volume popups now follow the menu bar's complete material,
  including Frosted, Clear and Liquid Glass, while keeping readable text surfaces
  and the opaque fallback when Windows disables transparency.

- Space pauses or resumes playback while the explicitly opened music popup has
  keyboard focus. Closing it restores the previous app; switching apps dismisses
  the popup. Held keys do not repeat, and no global shortcut is registered.
- Dock groups use larger mini-icons, a subtle glass highlight and a finer rim,
  following the Dock's selected material and transparency policy. Cached tiles
  also refresh when the material changes within the same light/dark palette.

- Click or drag the music panel's progress bar to seek in compatible audio and
  video players. Dragging previews the time locally and submits on release;
  track changes, lost capture and Escape cancel an unfinished gesture. Slow
  players keep only the latest pending destination, without extra polling.
- The volume icon in the menu bar opens a volume slider under it, with the
  percentage and a mute button, as the music panel shows them; another click
  closes it. Without an output device it still opens Windows' sound page
  (issue #55).
- The menu bar shows on every display, as on macOS: each display has the same
  bar at its own scale, keeps its own strip for maximized windows and hides on
  its own (full screen, automatic or intelligent hiding, revealed at its own
  top edge). The app name is dimmed on the displays where that app is not. The
  copies read nothing themselves: they draw what the primary bar reads and
  borrow its player, volume and usage readers when used, so their music, AI
  usage and volume popups open and work on their own display, one popup at a
  time. Windows' own flyouts (quick settings, notifications, networks) still
  open where Windows puts them, on the primary display. Settings → Menu bar →
  *On every display*, on by default.
- Moving the Dock to another display with the pointer no longer flashes the
  old Dock, at the other display's scale, before it slides in: the Dock's
  window stays out of view until its new content is on screen.
- The programs and the installer carry their full publisher details
  (company, copyright, file names), which unsigned programs left blank and
  antivirus heuristics distrust (issue #82).
- Badges that apps keep in Windows' notification platform now show on their
  Dock icons, as on the taskbar: the unread count of Outlook and other web
  apps installed from Edge, and of apps such as Telegram (Unigram) or
  WhatsApp. A count shows in a red pill (99+ past 99), a glyph as a red dot.
  Unlike the overlay icons of Teams or Slack, these never reach the Dock as
  calls: Muelle reads them, read-only and without notification text, with
  the SQLite that ships with Windows, and checks for changes once a second
  in microseconds. They follow Windows' "Show badges on taskbar apps"
  (issue #74).
- Firefox web apps (Firefox 143+) get their own Dock icon, as on the taskbar,
  instead of joining Firefox: their shortcuts open Firefox itself with
  `-taskbar-tab`, which Muelle now recognizes. A Firefox window that gets its
  private-browsing identity after it opens moves to the Private Browsing icon
  when focused, instead of staying under Firefox. Clicking Firefox no longer
  brings up a web app window. Also for LibreWolf, Waterfox, Floorp and Zen
  (issue #72).
- The Dock comes to another display sooner: about 0.2 s after the pointer
  reaches that display's bottom edge instead of about 0.4 s. The edges are
  sampled every frame only while the pointer is near one (every 80 ms
  elsewhere), the rest before moving is 180 ms instead of 250 ms, and moving
  the Dock no longer redraws the menu bar.

### Español

- Las configuraciones de firma exigen una versión común enviada por CI y rechazan
  metadatos de producto o versión incorrectos antes de subir archivos. El instalador
  muestra privacidad y permite desactivar consultas automáticas y uso de IA en una
  instalación nueva, conservando los ajustes existentes. Las políticas describen clima,
  ciudad y fondos. La firma de producción sigue pendiente de activación por SignPath.

- Los iconos visibles de la bandeja de Windows aparecen junto al caret de Muelle
  y conservan sus acciones de clic izquierdo/derecho. Windows controla cuáles
  aparecen, sin ajustes adicionales. El caret mantiene su popup de iconos
  ocultos sin mostrar la barra nativa; eventos y lectura compartida evitan sondeos periódicos.

- Los errores de cuota ya no confunden rechazos de permisos de Claude ni archivos
  de sesión bloqueados temporalmente con un cierre de sesión. Gemini respeta
  GEMINI_CLI_HOME y tokens aún vigentes; Antigravity conserva su propia fuente y
  descarta cuotas guardadas de otro cliente. Avisos específicos en los ocho idiomas.

- La recuperación del Dock oculto también observa el borde con una sola pantalla,
  para recuperarse de una franja de entrada tapada sin cambiar el foco del
  escritorio. Reutiliza el observador compartido; Siempre visible lo detiene
  cuando tampoco lo necesita la barra superior.

- Ajustes muestra más y explica menos. Lo que puede mostrar la barra
  superior es una cuadrícula de tarjetas, cada una con su aspecto real en la
  barra (la isla de música, los anillos de uso de IA, un ratón y unos
  auriculares con su batería, CPU, memoria y red, la campana, dos
  pantallas), que se ilumina al activarla. La visibilidad del Dock y de la
  barra son tres dibujos (siempre visible, aparece en el borde, se aparta de
  una ventana maximizada) y los elementos fijos del Dock son sus iconos. Las
  explicaciones pasan a un tooltip. Los dibujos de muesca y burbuja muestran
  una barra real, con la muesca colgando de ella y las burbujas dentro.

- La mascota siempre visible tiene más vida: al activarla saluda al momento
  con un doble salto; en el Dock camina más, salta, parpadea y sonríe entre
  descansos más cortos. De vez en cuando se va de un salto y camina dentro de
  la barra superior, más pequeña, por su hueco libre, y vuelve; con el Dock
  oculto por una ventana, también visita la barra. Solo mientras la barra se
  ve (respeta la ocultación automática e inteligente) y con animaciones
  activadas; un temporizador entre actos, sin sondeos. En la barra todos los
  personajes miden lo mismo (el cangrejo, el gato y el mochi salían más
  pequeños). Al pasar el ratón sonríe y salta; al hacer clic, pone cara de
  cariño y salta dos veces, sin quitar el foco. «Siempre visible» viene
  activado por defecto.

- Iconos del clima redibujados como los muestran las apps del Tiempo: un sol
  luminoso con degradado cálido, nubes suaves con volumen, una luna creciente
  con estrellas, lluvia brillante, copos de nieve, un rayo y bandas de niebla.
  Las mismas ilustraciones en el Dock y en el pronóstico, dibujadas una vez
  por actualización.

- El clima se puede desactivar desde su menú contextual del Dock; guarda solo
  esa preferencia y detiene sus suscripciones/actualizaciones. Previews más
  compactas, título encima y cierre a la derecha al hacer hover. Cerrar una
  ventana conserva el monitor y el ancho de paginación del popup.

- Las apps web registradas de Chrome conservan su identidad en el Dock aunque
  el acceso directo use chrome.exe. Reutilizan nombre/icono, anclaje y apertura.
  Las identidades tardías actualizan la agrupación al activarse, sin nuevo sondeo.

- El extremo del clima permite revelar el Dock en ocultación automática e
  inteligente, incluso durante el deslizamiento. Pasar entre iconos y tarjeta
  lo mantiene abierto sin ampliar el clima ni añadir consultas.

- Al restaurar una app maximizada desde su icono, la copia de la animación se
  coloca detrás del Dock antes de mostrarse, eliminando su colocación transitoria
  por encima del Dock. Sin retrasos ni timers extra.

- Se descartan las etiquetas nativas residuales de Inicio/barra de Windows al
  entrar al Dock tras minimizar la última app. La recuperación del foco reconoce
  controles internos y descarta eventos antiguos si otra app ya tiene el foco.
  No afecta tooltips de otras apps ni el panel de iconos ocultos; sin sondeo.

- La cabecera del popup sigue el pronóstico de la hora seleccionada: icono,
  temperatura, viento y sensación coherentes. Clic en una hora para consultarla;
  Hoy empieza con las condiciones actuales. El código diario solo se usa en
  las filas de resumen por días. Cambiar de hora no hace peticiones adicionales.

- La tarjeta del clima ya no desaparece ni deja un hueco al abrir previews de
  ventanas o grupos, ni al arrastrar iconos o archivos. Reutiliza la tarjeta y
  mantiene pausadas las consultas meteorológicas durante esas interacciones.

- La ubicación automática del clima muestra la ciudad detectada en Ajustes,
  el Dock y el popup. Resuelve el nombre tras un fix reciente de Windows y lo
  reutiliza sin consultas periódicas; la ciudad manual se guarda por separado.
  Eliminados el aviso de ubicación guardada y la fila de créditos de esta
  sección; las fuentes siguen en la documentación y el menú contextual del clima.

- Corregido el desplazamiento y hueco al pasar el cursor sobre el clima: su
  espacio permanece rígido durante la ampliación de iconos. Seleccionar un día
  muestra sus horas, rango diario de temperatura y amanecer/atardecer. Las páginas de horas usan la misma caché acotada de cinco
  días, sin peticiones ni timers extra; Hoy conserva la observación actual.

- El clima usa por defecto la ubicación automática de Windows y permite elegir
  una ciudad en Ajustes → Dock → Clima. La búsqueda solo consulta al enviarla,
  con peticiones limitadas y descarte de respuestas antiguas. El popup elimina
  la cruz y las acciones inferiores; sigue cerrándose con clic fuera y Esc.
  Los créditos del proveedor quedan en Ajustes.

- El clima libera expresamente sus targets, brushes y superficies de dibujo
  privados al cerrar/actualizar. Su tamaño en píxeles se mantiene estable
  durante el movimiento fraccional para evitar rasterizaciones innecesarias.
  El mantenimiento de reposo agrupa la liberación gráfica diferida, evitando
  crecimiento de memoria en aperturas repetidas sin esperar a la GPU ni vaciar
  la cola en cada fotograma.
- El clima se recupera tras suspensión, cambios de hora y fallos temporales de
  vista/suscripción de red, respetando backoff y una única petición. Los plazos
  estables evitan rearmar timers durante las animaciones. Alto contraste/lector
  de pantalla usa un pronóstico nativo de texto. Diagnóstico sin ubicación, URL ni contenido.

- Tarjeta azul de clima opcional dentro del Dock, con condición, temperatura
  e ilustraciones estáticas de sol y nubes. Reserva su propio espacio, acompaña
  la ampliación y ocultación y se adapta a los docks laterales.
  Ajustes solicita una ubicación aproximada de Windows con permiso, sin
  seguimiento continuo. Actualiza cada 30 min (60 en ahorro) mientras es visible,
  con caché y trabajador acotado. Al pulsar abre un popup del tema elegido, con
  hasta seis columnas horarias, cinco días, lluvia, viento y amanecer/atardecer.
  Cierra con clic fuera o Escape y admite teclado; abrirlo reutiliza la caché
  sin forzar consultas ni añadir sondeos de interfaz.

- Mascota permanente opcional para los seis personajes: descansa sobre el Dock
  visible, parpadea y da paseos cortos entre eventos. Cede ante la interacción
  y pantalla completa, se pausa al bloquear y queda estática en ahorro de energía
  o movimiento reducido. Poses en caché y temporizadores espaciados, sin sondeo continuo.

- Los menús de clic derecho heredan el material completo del Dock y el selector
  de idioma sigue la apariencia de la barra superior. Las previsualizaciones ya
  siguen el Dock; los grupos abiertos se cierran si cambia su material o pantalla.
  Los submenús nativos de carpetas y el modo accesible conservan el diseño de Windows.

- Los popups de música, uso de IA y volumen siguen el material completo de la
  barra superior: esmerilado, transparente y Liquid Glass, manteniendo la lectura
  del texto y el fondo opaco cuando Windows desactiva la transparencia.

- Espacio pausa o reanuda mientras el popup musical abierto con un clic tenga
  el foco. Cerrarlo devuelve el foco a la app anterior; cambiar de app cierra
  el popup. Mantener la tecla no repite la acción y no hay un atajo global.
- Los grupos del Dock tienen miniiconos mayores, reflejo suave y borde fino,
  siguiendo el material y la transparencia elegidos para el Dock. La caché
  también se renueva al cambiar de material sin cambiar la paleta clara/oscura.

- Pulsa o arrastra el progreso del panel multimedia para adelantar o retroceder
  en reproductores de audio y vídeo compatibles. El arrastre previsualiza el
  tiempo y envía el cambio al soltar; cambiar de pista, perder captura o Escape
  cancela un gesto sin terminar. Solo se conserva el último destino pendiente,
  sin consultas periódicas adicionales.
- El icono de volumen de la barra superior abre un control deslizante debajo,
  con el porcentaje y un botón de silencio, como en el panel de música; otro
  clic lo cierra. Sin dispositivo de salida sigue abriendo la página de sonido
  de Windows (issue #55).
- La barra superior aparece en todas las pantallas, como en macOS: cada una
  tiene la misma barra a su escala, reserva su propia franja para las ventanas
  maximizadas y se oculta por su cuenta (pantalla completa, ocultación
  automática o inteligente, y se revela en su propio borde superior). El
  nombre de la app se atenúa en las pantallas donde no está. Las copias no
  leen nada por sí mismas: dibujan lo que lee la barra principal y toman
  prestados sus lectores de reproducción, volumen y uso al usarlas, así que
  sus paneles de música, uso de IA y volumen se abren y funcionan en su propia
  pantalla, uno a la vez. Los paneles propios de Windows (ajustes rápidos,
  notificaciones, redes) se siguen abriendo donde los pone Windows, en la
  pantalla principal. Ajustes → Barra superior → *En todas las pantallas*,
  activado por defecto.
- Al llevar el Dock a otra pantalla con el puntero ya no destella el Dock
  anterior, a la escala de la otra pantalla, antes de entrar deslizándose: la
  ventana del Dock queda fuera de la vista hasta que su contenido nuevo está
  en pantalla.
- Los programas y el instalador llevan sus datos de editor completos
  (empresa, copyright, nombres de archivo), que iban vacíos y que las
  heurísticas de los antivirus miran con desconfianza en programas sin firma
  (issue #82).
- Las insignias que las apps guardan en la plataforma de notificaciones de
  Windows ya aparecen en sus iconos del Dock, como en la barra de tareas: los
  no leídos de Outlook y otras apps web instaladas desde Edge, y de apps como
  Telegram (Unigram) o WhatsApp. Un número va en una píldora roja (99+ a
  partir de 99) y un glifo, como un punto rojo. A diferencia de los iconos
  superpuestos de Teams o Slack, estas nunca llegan al Dock como llamadas:
  Muelle las lee, solo lectura y sin el texto de las notificaciones, con el
  SQLite que trae Windows, y comprueba si cambian una vez por segundo en
  microsegundos. Siguen el ajuste de Windows «Mostrar distintivos en las
  aplicaciones de la barra de tareas» (issue #74).
- Las apps web de Firefox (Firefox 143+) tienen su propio icono en el Dock,
  como en la barra de tareas, en vez de unirse a Firefox: sus accesos directos
  abren el propio Firefox con `-taskbar-tab`, que Muelle ahora reconoce. Una
  ventana de Firefox que recibe su identidad de navegación privada después de
  abrirse pasa al icono de Navegación privada al enfocarla, en vez de quedarse
  en Firefox. Pulsar Firefox ya no trae una ventana de app web. También para
  LibreWolf, Waterfox, Floorp y Zen (issue #72).
- El Dock llega antes a otra pantalla: unos 0,2 s después de que el puntero
  toque su borde inferior, en vez de unos 0,4 s. Los bordes se miran en cada
  fotograma solo mientras el puntero está cerca de uno (cada 80 ms en el
  resto), la espera antes de mudarse baja de 250 a 180 ms, y mudar el Dock ya
  no redibuja la barra superior.

## [0.1.26]

### English

- The browser-profile shortcut test accepts Windows runners whose temporary
  directory uses an 8.3 alias, without weakening profile identity checks.
- Accessory battery detection recovers stopped Windows discovery sources separately.
  Temporary USB errors preserve recent readings; disconnects and expiry clear them.
  Audio output changes keep the mouse reader and query schedule intact. HID++ has
  more time to finish slow G305 exchanges, with bounded, throttled failure diagnostics
  and the same normal 60-second interval.
- Selecting a mascot in Settings plays a five-second walk and greeting on the
  Dock. Selecting it again replays the demo; rapid choices replace the current
  preview instead of queuing animations. Windows animation preferences apply.
- Browser profiles now have separate Dock entries with the name and avatar
  published by Chrome. Pins and profile shortcuts reopen the right profile;
  compatible Edge, Brave, Vivaldi and Chromium metadata uses the same path.
  Profile avatars sit above the icon's upper-right corner without shrinking it.
  Generic browser entries no longer linger in recents after profile detection.
  Rechecking an unchanged avatar reuses its visual without rebuilding the Dock.
  Images load through the
  existing cached workers, without Explorer interception or background polling.
- Uninstall now waits for the Dock and watchdog to stop, restores the original
  Windows taskbar autohide preference and checks the result before deleting its
  backup. The uninstaller can restore it even if muelle.exe is missing. Failed
  verification stops uninstall before removing recovery data; an existing user
  preference for autohide remains enabled.
- Four more selectable wallpapers: a lakeside sunset, the Golden Gate Bridge,
  misty green hills and blue abstract waves. Small previews are bundled; full
  images are downloaded and integrity-checked when selected.
- Eight wallpaper choices now use refreshed images without changing their IDs.
  Their originals remain available at the old URLs for earlier app versions.

### Español

- La prueba de accesos directos de perfiles funciona si la carpeta temporal del
  runner usa un alias 8.3 de Windows, conservando la comprobación de identidad.
- La batería de accesorios recupera por separado los detectores detenidos de Windows.
  Los errores USB temporales conservan lecturas recientes; desconectar o caducar
  las retira. Cambiar la salida de audio conserva el lector del mouse y sus plazos.
  HID++ dispone de más margen para respuestas lentas del G305, con diagnósticos
  acotados y limitados, manteniendo el intervalo normal de 60 segundos.
- Elegir una mascota en Ajustes muestra una caminata y saludo de cinco segundos
  sobre el Dock. Pulsarla de nuevo repite la demostración; las elecciones rápidas
  sustituyen la anterior sin acumular animaciones. Respeta las animaciones de Windows.
- Los perfiles del navegador tienen entradas independientes en el Dock con el
  nombre y avatar publicados por Chrome. Los anclajes y accesos directos abren
  el perfil correcto; se aprovechan los mismos datos en Edge, Brave, Vivaldi y
  Chromium compatibles. El avatar queda sobre la esquina superior derecha sin
  reducir el icono. La detección de perfiles no deja un navegador genérico
  duplicado en recientes. Revisar un avatar sin cambios reutiliza su visual
  sin reconstruir el Dock.
  Las imágenes usan los trabajadores y la caché existentes, sin intervenir
  Explorer ni añadir sondeos periódicos.
- La desinstalación espera al cierre del Dock y su guardián, restaura el autohide
  original de Windows y comprueba el resultado antes de borrar el respaldo.
  Puede restaurarlo aunque falte muelle.exe. Si no se confirma, se detiene antes
  de eliminar datos de recuperación; conserva el autohide si el usuario ya lo tenía.
- Cuatro fondos más para elegir: un atardecer junto al lago, el puente Golden
  Gate, colinas verdes con niebla y ondas abstractas azules. Se incluyen
  miniaturas; la imagen completa se descarga y verifica al seleccionarla.
- Ocho fondos muestran imágenes renovadas sin cambiar sus IDs. Las imágenes
  originales siguen disponibles en sus rutas anteriores para versiones previas.

## [0.1.25]

### English

- Fixed the Dock jumping back to a display it had been brought to after the
  displays changed: with Windows+P switching between "PC screen only" and
  "Extend", or a monitor unplugged or rearranged, a hiding Dock now goes back
  to the primary display until the pointer brings it elsewhere, instead of
  reappearing on the other one (or on whatever display took its place). After
  displays change, or Windows rescales the Dock between displays with different
  scaling, the Dock is rebuilt at once.
- Fixed the Dock staying invisible, frozen or at the other display's scale for
  a second or more when brought to another display with the pointer: its
  window moved under a still pointer before Windows noticed the pointer in it,
  and the Dock and Windows then passed "the pointer left" back and forth at
  full speed, blocking the Dock until the mouse moved. The Dock now looks again
  once Windows has caught up. The log notes display changes, when the Dock
  moves to another display, and why it did not when the pointer rested on
  another display's edge.
- Store apps show their logo without the coloured square behind it, as their
  taskbar button does (issue #73): Muelle uses the package's own logo, its light
  form on a light taskbar, and the shell's image only for apps without one.
- Apps' unread indicators show on their Dock icons, as on the taskbar (issue
  #65): the red dot or count Slack, Zoom or Teams put on their taskbar button
  appears at the top right of their icon, in place of the attention dot. Muelle
  follows Windows' "Show badges on taskbar apps" setting, without a separate
  switch in Settings, and returns overlay handling to Explorer when badges are
  disabled or Muelle exits. An app already open when Muelle starts may need a
  restart to show it.
- Release verification now also checks the final installer with Windows
  Attachment Services using its HTTPS download origin. Rejection, unavailable
  verification or changed/removed bytes stop publication before updater metadata
  is produced. This does not replace Microsoft's review of antivirus detections.

### Español

- Corregido el Dock que volvía solo a una pantalla a la que se había llevado
  después de cambiar las pantallas: al alternar con Windows+P entre «Solo
  pantalla de PC» y «Ampliar», o al desconectar o reordenar un monitor, un Dock
  que se oculta vuelve a la pantalla principal hasta que el puntero lo lleve a
  otra, en vez de reaparecer en la otra (o en la que ocupara su lugar). Tras un
  cambio de pantallas, o cuando Windows reescala el Dock entre pantallas con
  distinta escala, el Dock se reconstruye al momento.
- Corregido el Dock que se quedaba invisible, congelado o a la escala de la
  otra pantalla durante un segundo o más al llevarlo con el puntero a otra
  pantalla: su ventana se movía bajo un puntero quieto antes de que Windows
  viera el puntero dentro, y el Dock y Windows se pasaban «el puntero salió» a
  toda velocidad, bloqueando el Dock hasta mover el ratón. Ahora el Dock vuelve
  a mirar cuando Windows se ha puesto al día. El registro anota los cambios de
  pantallas, cuándo el Dock pasa a otra y por qué no lo hizo al dejar el
  puntero en el borde de otra pantalla.
- Las apps de la Tienda muestran su logo sin el cuadrado de color detrás, como
  su botón de la barra de tareas (issue #73): Muelle usa el logo del paquete,
  su forma clara con la barra clara y la imagen del shell solo para las apps
  que no tienen logo propio.
- Los indicadores de mensajes sin leer de las apps se ven en sus iconos del
  Dock, como en la barra de tareas (issue #65): el punto rojo o el número que
  Slack, Zoom o Teams ponen en su botón aparece arriba a la derecha de su
  icono, en lugar del punto de atención. Muelle sigue la configuración de
  Windows «Mostrar distintivos en las aplicaciones de la barra de tareas», sin
  un interruptor separado en Ajustes, y devuelve a Explorer la gestión de las
  insignias al desactivarlas o cerrar Muelle. Una app ya abierta al iniciar
  Muelle puede necesitar reiniciarse para mostrarlo.
- La verificación de releases comprueba además el instalador final con Windows
  Attachment Services y su origen HTTPS de descarga. Un rechazo, una comprobación
  no disponible o bytes cambiados/eliminados detienen la publicación antes de
  generar metadatos del actualizador. No sustituye la revisión de Microsoft.

## [0.1.24]

### English

- Liquid Glass replaces Aurora in Appearance for the Dock and menu bar (#67).
  Neutral edge reflections and a brighter rim approximate curved glass with
  static compositor layers, without capture or continuous animation. Frosted
  glass is unchanged. Both Windows palettes and the opaque energy/transparency
  fallback are supported; saved Aurora choices migrate to Liquid Glass.
- Five more mascots: a tabby cat, a red fox, a capybara, a mochi (a white blob
  whose mitten hands move with its mood) and a chibi girl with a bun, whose
  hands also follow her mood, in pixel art. Each has the same five expressions
  and animations as Claude's crab: happy, in love, sad with a tear, asleep, and
  walking across the Dock. Choose one under Settings > Dock; each preview uses
  its own dock sprites over a backdrop of its world. Claude's crab remains the
  default, and the website showcases all six.
- The mascot comes out for more moments, each where it belongs: under the
  battery icon when it falls to 20 % or 10 % on battery or is full while
  charging; under the network icon when the connection has been lost for a few
  seconds (brief drops say nothing) and when it is back; on the recycle bin
  when it is emptied; across the Dock to say hello the first time each day
  (after start, waking up or unlocking); in the middle of the Dock after an
  update. Without the menu bar on screen, its moments come to the Dock. An
  optional break reminder (Settings > Dock, off by default) has it yawn after
  90 minutes of work without a pause. All from events the dock already
  receives; only the reminder adds a timer, once a minute, while it is on.

### Español

- Liquid Glass sustituye a Aurora en Apariencia para el Dock y la barra (#67).
  Reflejos neutros y un borde más definido aproximan el vidrio curvo mediante
  capas estáticas del compositor, sin capturas ni animación continua. Se conserva
  el esmerilado. Respeta ambas paletas de Windows y el modo opaco por energía o
  transparencia; las preferencias de Aurora migran a Liquid Glass.
- Cinco mascotas más: un gato atigrado, un zorro, un capibara, un mochi (una
  bolita blanca que mueve las manos según su ánimo) y una chica chibi con moño,
  cuyas manos también siguen su ánimo, en pixel art. Cada una comparte las cinco
  expresiones y animaciones del cangrejo de Claude: alegría, amor, tristeza con
  una lágrima, sueño y paseo por el Dock. Se eligen en Ajustes > Dock y tienen
  una vista previa con sus sprites sobre el fondo de su mundo. El cangrejo de
  Claude sigue siendo la opción predeterminada; la web muestra las seis.
- La mascota aparece en más momentos, cada uno en su sitio: bajo el icono de
  la batería cuando baja al 20 % o al 10 % sin cargador o se llena cargando;
  bajo el icono de red cuando la conexión lleva unos segundos perdida (los
  cortes breves no dicen nada) y cuando vuelve; sobre la papelera al vaciarla;
  cruzando el Dock para saludar la primera vez de cada día (al iniciar, al
  despertar o al desbloquear); en el centro del Dock tras una actualización.
  Sin la barra superior en pantalla, sus momentos van al Dock. Un recordatorio
  de descanso opcional (Ajustes > Dock, desactivado por defecto) la hace
  bostezar tras 90 minutos de trabajo sin pausa. Todo con eventos que el dock
  ya recibe; solo el recordatorio añade un temporizador, cada minuto, mientras
  está activo.

## [0.1.23]

### English

- Frosted glass now adapts to Windows' light/dark shell palette, with a lighter
  tint that reveals the backdrop while keeping text panels readable (#60).
  Material presets no longer force Settings into light or dark mode; explicit
  Light/Dark choices still work. Windows transparency and energy policies apply.
- Settings now offers 20 wallpapers in four masonry columns. Only small offline
  previews are bundled; full-resolution images download from GitHub on selection,
  are verified and cached for offline reuse. Opening the gallery does not fetch
  originals, and download failures preserve the current wallpaper.
- Changing a wallpaper from Settings now notifies the Dock directly and renews
  existing glass surfaces without waiting for a theme change. Wallpaper and DWM
  notifications preserve open previews and player controls when the theme is
  unchanged; duplicate events are coalesced without polling.
  The gallery uses Windows' persisted desktop setting and shell notification to
  reduce the interval where acrylic still shows the previous image.
- The menu bar can have a theme of its own (issue #54): turn off "Same theme
  for the menu bar" in Settings → Appearance and pick one for the menu bar and
  its panels, independently of the dock. By default it still shares the
  dock's theme, and existing settings are unchanged.
- Release now scans the final Dock, Settings and installer bytes with Microsoft
  Defender before creating updater metadata or a draft release, and retains
  hashes, signature details and scan evidence. Detections and incomplete scans
  stop publication; runtime app behavior is unchanged.
- Fixed the menu bar's "^" button starting the first hidden tray app right
  after opening the panel (issue #52). It now opens it with Space instead of
  Enter, whose key-up reached the panel's first icon, and sends no key unless
  the taskbar actually took the focus.
- Windows no longer open or stay with their title bar under the menu bar
  (issue #53): one that comes to the front, or is let go of after a drag, with
  its top edge under the visible bar moves just below it, as on macOS. Firefox
  popups from `window.open()` opened at the very top and lost their close
  button. Maximized, full-screen and borderless windows are left alone, as is
  everything while the bar auto-hides. Event-driven, no polling.
- Long folder lists in the Dock can be scrolled again (issue #56). Windows let
  them grow to the whole screen, where the Dock and the menu bar covered their
  scroll arrows; each list now fits between the two, so both arrows show and
  scroll it on hover, as in any Windows menu.
- Optional system monitor in the menu bar (issue #64), under Settings > Menu
  bar: CPU and memory over upload and download speed, in two small columns
  left of the status icons; clicking it opens Task Manager. Off by default.
  While on, three cheap kernel queries every 2 s, only while the bar is on
  screen: nothing while it is hidden, auto-hidden or under a full-screen app.
- Menu bar visibility is now one choice, as the Dock's (issue #61): Always
  visible, Automatic or the new Intelligent, which shows the bar unless the
  active window reaches under it, with the top edge revealing it meanwhile.
  Intelligent reserves no strip of the screen, so maximized windows use the
  full height. Existing choices are kept; it reuses the window events the dock
  already follows, with no polling.
- Opening an app that already runs in the notification area (Rainmeter, issue
  #59) now bounces its icon twice instead of up to 10 s: such apps may open no
  window when started again. One process lookup per click, only for apps
  without windows.

### Español

- El cristal esmerilado sigue el modo claro/oscuro de Windows, con menos tinte
  para dejar ver el fondo y paneles legibles (#60). Los materiales ya no fuerzan
  Ajustes a claro u oscuro; las opciones Claro/Oscuro explícitas se conservan.
  Se respetan las políticas de transparencia y energía de Windows.
- Ajustes ofrece 20 fondos en cuatro columnas masonry. Solo las miniaturas van
  incluidas; los originales se descargan de GitHub al elegirlos, se verifican y
  quedan disponibles sin conexión. Abrir la galería no descarga originales y un
  fallo de descarga conserva el fondo actual.
- Cambiar el fondo desde Ajustes ahora avisa directamente al Dock y renueva el
  cristal existente sin esperar un cambio de tema. Las notificaciones del fondo
  y de DWM conservan las previsualizaciones y controles abiertos si el tema no
  cambia; los eventos repetidos se agrupan sin consultas periódicas.
  La galería usa el ajuste persistente del escritorio y su notificación nativa
  para reducir el intervalo en que el cristal muestra la imagen anterior.
- La barra superior puede tener su propio tema (issue #54): desactiva "Mismo
  tema para la barra superior" en Ajustes → Apariencia y elige uno para la
  barra y sus paneles, independiente del dock. Por defecto sigue usando el
  tema del dock, y los ajustes existentes no cambian.
- Release analiza los binarios finales del Dock, Ajustes y el instalador con
  Microsoft Defender antes de crear el manifiesto del actualizador o el borrador,
  conservando hashes, firmas y el resultado. Las detecciones o análisis fallidos
  detienen la publicación; no cambia el funcionamiento de la app.
- Corregido el botón «^» de la barra superior, que abría el primer icono oculto
  de la bandeja justo después de mostrar el panel (issue #52). Ahora lo abre
  con Espacio en vez de Enter, cuya tecla al soltarse llegaba al primer icono
  del panel, y no envía ninguna tecla si la barra de tareas no recibió el foco.
- Las ventanas ya no se abren ni se quedan con la barra de título bajo la barra
  superior (issue #53): la que pasa al frente, o se suelta tras arrastrarla, con
  su borde superior bajo la barra visible baja justo debajo, como en macOS. Los
  popups de Firefox con `window.open()` se abrían arriba del todo y perdían el
  botón de cerrar. No se tocan las ventanas maximizadas, a pantalla completa ni
  sin bordes, ni nada mientras la barra se oculta sola. Por eventos, sin sondeos.
- Las listas largas de las carpetas del Dock vuelven a poder desplazarse (issue
  #56). Windows las dejaba crecer hasta ocupar toda la pantalla, donde el Dock y
  la barra superior tapaban sus flechas de desplazamiento; ahora cada lista cabe
  entre ambos, así que las dos flechas se ven y la desplazan al pasar el ratón,
  como en cualquier menú de Windows.
- Monitor del sistema opcional en la barra superior (issue #64), en Ajustes >
  Barra superior: CPU y memoria sobre la velocidad de subida y bajada, en dos
  columnas pequeñas a la izquierda de los iconos de estado; al hacer clic abre
  el Administrador de tareas. Desactivado por defecto. Activado, hace tres
  consultas baratas al sistema cada 2 s y solo con la barra en pantalla: nada
  mientras está oculta, se oculta sola o hay una app a pantalla completa.
- La visibilidad de la barra superior es ahora una sola elección, como la del
  Dock (issue #61): Siempre visible, Automática o la nueva Inteligente, que
  muestra la barra salvo cuando la ventana activa llega debajo de ella; mientras
  tanto, el borde superior la muestra. Inteligente no reserva franja de
  pantalla, así que las ventanas maximizadas usan toda la altura. Se conservan
  las elecciones guardadas; usa los eventos de ventana que el dock ya sigue,
  sin sondeos.
- Abrir una app que ya está en marcha en el área de notificaciones (Rainmeter,
  issue #59) hace rebotar su icono dos veces en vez de hasta 10 s: estas apps
  pueden no abrir ninguna ventana al iniciarlas de nuevo. Una consulta de
  procesos por clic, solo para apps sin ventanas.

## [0.1.22]

### English

- Added Simplified Chinese, Hindi, Arabic, Bengali and Portuguese to Settings,
  Dock menus and menu-bar panels. Language now uses a dropdown with native
  language names and an Automatic option that follows Windows. Arabic Settings
  use a right-to-left layout; native labels respect their text's reading direction.
  The website's Settings preview now offers the same languages and RTL layout.
- Added an offline wallpaper gallery to Appearance with 12 desktop backgrounds.
  Selecting an image applies it through Windows; opening the gallery leaves the
  current background untouched. Small lazy-loaded previews, serialized background
  work and embedded originals keep the gallery independent of network access.
- Intelligent hiding now measures only the visible part of the active window:
  its invisible resize borders reaching into the Dock no longer hide it.
- The Genie minimize animation now defaults to Fast (0.35 s). Saved speed
  choices remain unchanged.
- Fixed the "Show hidden icons" tooltip appearing over the desktop after closing
  a full-screen app or the last window (issue #48). Windows gave the focus to
  the hidden taskbar; the dock now hands it to the window in front, or to the
  desktop. The menu bar's hidden-icons button keeps working.
- Window previews always have their close button, and icons always bounce when
  an app asks for attention: both Settings switches were removed and their
  saved values are ignored.
- New Appearance section in Settings (issue #50): the dock, the menu bar and
  their menus and panels follow Windows by default (Automatic) or take one of
  five themes: Light, Dark, Frosted glass, Clear and Aurora, each previewed over
  your own wallpaper. Glass themes fall back to solid while Windows transparency
  is off. Settings follows the chosen theme too. No new timers or polling.
- Dock visibility now uses one dropdown: Always visible, Automatic or
  Intelligent. New installs and Reset use Intelligent; existing choices are
  preserved. Fixed policy transitions and pending input; menus and held clicks
  keep the Dock open, and release/cancellation resumes the existing hide delay.
  The context-menu toggle also keeps the selected policies mutually exclusive.
- Internal: split the dock coordinator into private modules by responsibility,
  keeping its shared state, event entry points, timers and behavior unchanged.
- Battery percentage, Search, Task View and Widgets now follow Windows settings
  directly. Removed their duplicate Settings switches and retired saved overrides.
  Search changes also update through registry notifications; no new polling.
- Bluetooth now follows Windows automatically: its menu-bar icon appears only
  while a Bluetooth radio is on. Removed the duplicate Settings toggle and
  retired saved overrides. State/hotplug events update the icon without polling.
- Fixed window previews disappearing while moving diagonally from the Dock icon
  towards an outer card. The handoff area follows the picker width on every Dock
  edge and delayed mouse-leave messages no longer cancel a newer hover.
- The music/video popup now shows playback progress and elapsed/total time when
  provided by the player. The speaker button on its right opens a vertical volume
  capsule beside the player, with mute at the bottom. Timeline events and the
  local timer stop when hidden; progress updates retain the existing visual tree.
- Added an opt-in setting under Settings > Windows to show other workspaces. With
  compatible shell-cloaking window managers (such as komorebi's Cloak mode),
  clicking a pinned app can reuse its existing window instead of launching
  another instance. Also includes other Windows virtual desktops; app-cloaked
  and inherited-cloak windows remain excluded. No additional polling.

### Español

- Añadidos chino simplificado, hindi, árabe, bengalí y portugués en Ajustes,
  menús del Dock y paneles de la barra superior. El idioma se elige en un
  desplegable con nombres nativos y Automático para seguir Windows. Ajustes
  admite distribución de derecha a izquierda en árabe; las etiquetas nativas
  respetan el sentido de lectura de su texto. La vista previa de Ajustes en la
  web ofrece los mismos idiomas y la distribución RTL.
- Galería de 12 fondos de pantalla sin conexión en Apariencia. Elegir una imagen
  la aplica mediante Windows; abrir la galería conserva el fondo actual.
  Miniaturas ligeras bajo demanda, trabajo en segundo plano y originales
  incluidos en Ajustes, sin dependencia de conexión ni consultas periódicas.
- La ocultación inteligente mide solo la parte visible de la ventana activa:
  sus bordes invisibles de redimensionado ya no ocultan el Dock al rozarlo.
- El efecto genio al minimizar ahora viene en velocidad Rápida (0,35 s).
  Se conservan las velocidades guardadas.
- Corregido el globo «Mostrar iconos ocultos» que aparecía sobre el escritorio
  al cerrar una app a pantalla completa o la última ventana (issue #48). Windows
  daba el foco a la barra de tareas oculta; ahora el dock lo pasa a la ventana
  del frente o al escritorio. El botón de iconos ocultos de la barra superior
  sigue funcionando.
- Las previsualizaciones de ventanas siempre tienen su botón de cerrar y los
  iconos siempre rebotan cuando una app pide atención: se quitaron ambos
  interruptores de Ajustes y se ignoran sus valores guardados.
- Nueva sección Apariencia en Ajustes (issue #50): el dock, la barra superior y
  sus menús y paneles siguen a Windows por defecto (Automático) o usan uno de
  cinco temas: Claro, Oscuro, Cristal esmerilado, Transparente y Aurora, cada uno
  con su vista previa sobre tu propio fondo de pantalla. Los temas de cristal se
  ven sólidos mientras Windows tenga la transparencia desactivada. Ajustes
  también sigue el tema elegido. Sin temporizadores ni sondeos nuevos.
- Visibilidad del Dock en un único desplegable: Siempre visible, Automática
  o Inteligente. Las instalaciones nuevas y Restablecer usan Inteligente;
  se conservan las elecciones anteriores. Corregidas las transiciones y
  pulsaciones pendientes; menús y pulsaciones mantienen el Dock abierto y al
  terminar se retoma el retraso existente. El menú contextual también evita
  activar ambas políticas a la vez.
- Interno: separado el coordinador del dock en módulos privados por
  responsabilidad, conservando estado, eventos, temporizadores y comportamiento.
- Porcentaje de batería, Búsqueda, Vista de tareas y Widgets siguen directamente
  los ajustes de Windows. Retirados sus interruptores duplicados y preferencias
  antiguas. Búsqueda también se actualiza por eventos del registro, sin sondeo.
- Bluetooth sigue automáticamente a Windows: su icono aparece solo cuando hay
  una radio Bluetooth encendida. Retirados el interruptor duplicado de Ajustes
  y las preferencias antiguas. Los eventos de estado/hardware actualizan el
  indicador sin sondeo periódico.
- Corregido el cierre de previsualizaciones al ir en diagonal desde el icono
  hacia una miniatura lateral. La zona de paso se adapta al selector en cada
  borde del Dock; las salidas tardías del ratón no cancelan un hover más reciente.
- El popup de música/vídeo muestra el progreso y los tiempos transcurrido/total
  cuando el reproductor los proporciona. El icono de audio a la derecha abre una
  cápsula de volumen vertical junto al panel, con silencio debajo. Se detiene el
  seguimiento y el temporizador al ocultar el popup, sin reconstruirlo en cada avance.
- Añadida una opción desactivada por defecto en Ventanas para mostrar ventanas
  de otros espacios de trabajo. Con gestores compatibles (como el modo Cloak
  de komorebi), permite reutilizar la ventana de una app fijada en vez de abrir
  otra instancia. También incluye otros escritorios virtuales de Windows;
  siguen excluidas las ventanas ocultas por la app o por herencia. Sin sondeo nuevo.

## [0.1.21]

### English

- Removed Muelle's custom notification cards, notification CLI/IPC and banner
  settings. Windows notifications remain managed by Windows; native dock
  attention indicators and bounce are retained.
- Added optional intelligent Dock hiding, disabled by default. When enabled,
  maximized windows use the full work area and the Dock hides when the active
  app overlaps it. Enable it independently of always-auto-hide in Settings.
- Claude Desktop background processes no longer imply active use. Native Claude
  Code is distinguished from Desktop, and missing credentials name the required
  Claude Code sign-in instead of promising Desktop authentication works.
- Recreate dock/menu-bar backdrop materials on Windows theme/colorization changes,
  even when cached light/glass flags are unchanged.

### Español

- Retirados los banners personalizados, su CLI/IPC y sus ajustes. Windows
  conserva sus notificaciones; permanecen el indicador de atención y el rebote
  del Dock.
- Añadida ocultación inteligente del Dock, desactivada por defecto. Al activarla,
  las ventanas maximizadas aprovechan el área útil completa y el Dock se oculta
  si la app activa ocupa su espacio, independientemente del auto-hide.
- Claude Desktop cerrado en segundo plano ya no cuenta como uso activo. Se
  distingue el cliente nativo de Claude Code de Desktop y, sin credenciales,
  se indica cómo iniciar sesión en Claude Code.
- Los cambios de tema/color del compositor reconstruyen el cristal del Dock y
  la barra, aunque las opciones de claro/oscuro y transparencia no hayan cambiado.

## [0.1.20]

### English

- Energy-saver changes now update the shared transparency state directly from
  Windows power callbacks before redrawing the dock and menu bar, with an
  initial state notification and a fallback for older systems. No idle polling.
- Dock unread counts now take precedence over generic attention dots, avoiding
  overlapping badges. Counts update and clear without rebuilding the dock.
- Fixed the music popup's mute hit target and removed the stray volume-slider
  dot. Volume updates keep using retained visuals and coalesced audio writes.
- Web apps installed from a browser (Edge, Chrome) get their own dock icon, as
  on the Windows taskbar, instead of joining the browser's. A pinned web app
  shows the name and icon of its shortcut, and clicking it switches to its open
  window instead of opening another.
- Spring-loaded drag and drop now opens app groups on hover and allows dropping
  files onto member apps. Hovering over an app with multiple windows cycles
  through them while dragging, with tactile icon bounces when a spring action
  triggers. Files can now be dropped onto pinned `.lnk` shortcuts as well as
  `.exe` targets.

### Español

- Los cambios del ahorro actualizan el estado de transparencia directamente
  desde Windows antes de redibujar el dock y la barra, con estado inicial y
  respaldo para sistemas anteriores. Sin sondeo en reposo.
- El contador del Dock tiene prioridad sobre el punto de atención, evitando
  insignias superpuestas. Se actualiza y se borra sin reconstruir el dock.
- Corregida la zona de clic de silencio en música y retirado el punto suelto
  del volumen. Se conservan los gráficos y las escrituras de audio agrupadas.
- Las aplicaciones web instaladas desde un navegador (Edge, Chrome) tienen su
  propio icono en el dock, como en la barra de Windows, en vez de unirse al del
  navegador. Una aplicación web anclada muestra el nombre y el icono de su acceso
  directo, y al hacer clic cambia a su ventana abierta en vez de abrir otra.
- El arrastre con apertura automática ahora despliega grupos de apps al mantener
  el cursor y permite soltar archivos en sus aplicaciones miembro. Mantener el
  arrastre sobre una app con varias ventanas alterna entre ellas, con un salto
  táctil en el icono al activarse. Ahora se pueden soltar archivos en accesos
  directos `.lnk` fijados además de ejecutables `.exe`.

## [0.1.19]

### English

- Added Dock settings for Start, Downloads and Recycle Bin visibility, optional File Explorer
  pinning, three spacing presets with previews, and three auto-hide animation
  speeds. Existing appearance and edge activation delays remain the defaults.
- Start, Downloads and Recycle Bin can also be hidden with "Remove from Dock"
  in their context menus. Settings refreshes their saved visibility on focus.
- Removed Muelle's moon shortcut from the menu bar. Do Not Disturb remains in
  Settings and clears queued banners while keeping unread badges.
- Fixed the dock appearing over full-screen playback controls (#33). Full-screen
  detection now follows owned controls, distinguishes custom-frame maximized
  windows, and reacts to in-place size changes without permanent polling.
- Added Z.ai GLM Coding Plan usage limits to the menu bar island. The 5-hour rolling quota and weekly plan limits appear alongside their reset times whenever OpenCode CLI is active with a configured Z.ai Coding Plan key.
- Fixed notification controls and stray conditional text appearing in Menu Bar
  settings. Each page now starts at the top when selected. Failed preference
  writes remain retryable and keep Settings open until changes can be saved.
- Fixed stale reset-confirmation timers; added Settings rendering and save-failure
  regression checks to CI without new runtime dependencies.
- Settings now shows the actual Windows state for automatic Search, Task View,
  Widgets and battery-percentage switches. Explicit choices remain authoritative;
  system values are display-only and refresh on focus without idle polling.
- Added macOS-style glass notification banners supporting configurable screen positions (top-right or bottom-right), auto-dismiss with hover pause, click-to-activate, and dismiss button or middle-click.
- Added red unread notification count badges on dock icons, cleared automatically when the app is focused or dismissed.
- Added dock icon attention bounce on shell alert events (`HSHELL_FLASH`), respecting Windows reduced-motion settings.
- Added Do Not Disturb (Focus) toggle in the menu bar to silence banners while preserving dock badges.
- Added local notification CLI and IPC: `muelle notify --title <TITLE> --body <BODY> [--app <APP>] [--icon <PATH>] [--duration <SECS>]` via lightweight zero-polling `WM_COPYDATA`.
- New Settings → Notifications section with toggles for banners, position, duration, badges, attention bounce, and Do Not Disturb.
- Hover previews on dock icons now display a close button ("✕") at the top-left
  corner on hover, allowing individual windows to close gracefully via WM_CLOSE
  without activating them.
- Middle-clicking any window preview thumbnail or minimized window in the dock
  now closes that window directly.
- Window previews now support single-window apps as well as multi-window apps,
  automatically re-layout when windows close, and close the popup when all
  windows have closed.
- New setting in Settings → Windows: "Show close button on previews" (on by default).
- Added macOS-style traffic light symbols (close ✕, minimize −, and zoom opposing diagonal expand triangles) to the Settings window controls, smoothly revealed upon hovering the buttons.
- Notification banners now trigger automatically when desktop applications (such as WhatsApp, Slack, Telegram, or Discord) request attention in the background, smoothly displaying macOS glass banners with click-to-activate.
- Suppressed redundant native Windows toast rectangular popups while Muelle is running, restoring Windows toast settings on exit.

### Español

- Añadidos ajustes del Dock para ocultar Inicio, Descargas y Papelera, dejar de mantener
  Explorador fijado, elegir tres espaciados con previsualización y tres velocidades
  de animación al ocultar. Se conservan el aspecto y las esperas actuales por defecto.
- Inicio, Descargas y Papelera también se pueden ocultar con «Quitar del Dock»
  en sus menús contextuales. Ajustes refleja su visibilidad guardada al recuperar el foco.
- Retirado el acceso de luna de la barra superior. No molestar se mantiene en
  Ajustes y descarta banners pendientes sin borrar las insignias.
- Corregido el dock que aparecía sobre los controles de reproducción en pantalla
  completa (#33). La detección contempla controles flotantes vinculados a su
  ventana, distingue ventanas maximizadas con marco propio y atiende cambios de
  tamaño sin sondeo permanente.
- Incorporado el uso del plan Z.ai GLM Coding Plan a la isla de la barra superior. El cupo móvil de 5 horas y el límite semanal aparecen junto con sus horas de reinicio cuando OpenCode CLI está en ejecución con una clave de Z.ai Coding Plan configurada.
- Corregidas las opciones de Notificaciones y el texto de una condición que
  aparecían en Barra superior. Cada sección comienza arriba al seleccionarla.
  Los cambios que fallen al guardarse se conservan para reintentar y Ajustes
  permanece abierto hasta poder guardarlos.
- Corregidos los temporizadores antiguos de confirmación al restablecer;
  añadidas pruebas de pantallas y fallos de guardado a CI sin nuevas dependencias.
- Ajustes muestra el estado real de Windows en los interruptores automáticos de
  Búsqueda, Vista de tareas, Widgets y porcentaje de batería. Las elecciones
  explícitas tienen prioridad; los valores del sistema solo se muestran y se
  releen al recuperar el foco, sin sondeo en reposo.
- Incorporadas alertas en banners de cristal estilo macOS con posición configurable (superior o inferior derecha), desaparición automática con pausa al pasar el cursor, clic para activar y botón de cierre o clic central para descartar.
- Incorporadas insignias rojas de contador de notificaciones pendientes en los iconos del dock, eliminadas automáticamente al enfocar la app o descartar sus avisos.
- Incorporada animación de rebote de atención en el dock cuando una app solicita atención (`HSHELL_FLASH`), respetando las preferencias de movimiento reducido de Windows.
- Incorporado conmutador de concentración / «No molestar» en la barra superior para silenciar avisos manteniendo las insignias en el dock.
- Incorporada interfaz local por línea de comandos e IPC: `muelle notify --title <TÍTULO> --body <CUERPO> [--app <APP>] [--icon <RUTA>] [--duration <SEGS>]` mediante `WM_COPYDATA` ligero y sin sondeos.
- Nueva sección Ajustes → Notificaciones con opciones de banners, posición, duración, insignias, rebote de atención y No molestar.
- Las previsualizaciones al pasar el cursor sobre los iconos del dock ahora muestran
  un botón de cerrar («✕») en la esquina superior izquierda al posarse sobre ellas,
  permitiendo cerrar ventanas individuales mediante WM_CLOSE sin activarlas.
- Hacer clic central en cualquier miniatura de previsualización o en ventanas
  minimizadas en el dock ahora cierra esa ventana directamente.
- Las previsualizaciones ahora admiten tanto apps de una sola ventana como multi-ventana,
  recalculando la disposición automáticamente al cerrarse ventanas y cerrando la ventana
  emergente cuando no quedan más ventanas abiertas.
- Nuevo ajuste en Ajustes → Ventanas: «Mostrar botón de cerrar en previsualizaciones»
  (activado por defecto).
- Incorporados símbolos estilo macOS en los botones de semáforo de la ventana de Ajustes (cerrar ✕, minimizar − y ampliar con triángulos opuestos en diagonal), mostrados con suavidad al posar el cursor.
- Las alertas en banners ahora se activan automáticamente cuando las aplicaciones de escritorio (como WhatsApp, Slack, Telegram o Discord) solicitan atención en segundo plano, mostrando banners de cristal estilo macOS que se activan al hacer clic.
- Supresión de los avisos rectangulares nativos de Windows mientras Muelle está en ejecución, restaurando el ajuste de Windows al salir.

## [0.1.18]

### English
- A folder or window picker left open no longer re-sends its unchanged visuals
  to the compositor every 50–60 ms: once open, it redraws only when the item
  under the pointer changes, so Windows does no composition work while it rests.
- Fixed island popup edge cases: AI cards stay within the display at high DPI,
  with clipped scrolling and reachable buttons. Volume drags cancel safely when
  the layout changes; audio-only updates reuse current system/provider data.
  Popups without room for their trigger close, repeated refresh clicks are
  disabled while busy, and failed media reads no longer retain the previous song.
  Scrolling reuses GPU visuals without extra idle polling or quota requests.
- Music now shows circular Windows media artwork in the island and its popup,
  with a bundled offline fallback. The popup adds system volume and mute controls;
  the thumb and percentage respond immediately, with coalesced audio writes and
  retained visuals. Audio events avoid unrelated system queries and full redraws
  for percentage-only changes. Release/cancellation does not steal app focus.
- Dock and island-style previews use the current monitor's wallpaper when available.
  Notch/bubble illustrations have clearer content and unobstructed selection marks. Nested
  options and sliders have fewer icons, and the GitHub star is filled yellow.
- Settings now illustrate Dock placement, island styles and Genie speeds, with
  native keyboard-selectable options, clearer icons and shorter descriptions.
  A permanent sidebar link opens Muelle on GitHub to explore and star the project.
- Settings → Dock → Position on screen: Left, Bottom or Right, as on macOS.
  Bottom stays the default. On a side the dock runs top to bottom below the
  menu bar, icons grow and show their names inward, menus, groups and window
  previews open beside the icon, the genie flies sideways into the dock, a
  hidden dock comes out of its side edge (on any display), and maximized
  windows end beside it. No top position: that edge belongs to the menu bar.
- Separated manual SignPath test builds from public releases and updater output.
  Signature verification now records Windows' detailed result and the file hash,
  checks the expected signer, and keeps strict integrity checks in both modes.
  Test-certificate trust is temporary and restricted to GitHub-hosted runners.
- Settings → Menu bar → Show what's playing (issue #28). The music half of
  the island could not be turned off; now it can, and with AI usage off too
  the menu bar shows no island at all. Off, Muelle also stops following media
  sessions. On by default, as before.
- Added "End task" beside "Quit" in a running app's context menu, including apps
  inside dock groups (issue #26). Force termination runs outside the UI thread
  against process handles captured for that menu. Explorer, critical/shared hosts
  and inaccessible processes are excluded; cancelling the menu changes nothing.
- Hardened "End task" against windows closed or added while its menu is open,
  including independent windows outside the dock's current desktop. All selected
  processes are checked before termination; an outdated selection is refused
  instead of ending a background process or partially applying the request.
- Settings → Windows → Genie speed (issue #27): Normal, Fast or Faster.
  Normal is the speed the genie always had (0.5 s, close to the macOS Dock)
  and stays the default; Fast takes 0.35 s and Faster 0.25 s, minimizing and
  restoring alike. The change applies to the next window at once.
- Added a persistent red attention badge for apps that request attention through
  Windows, including grouped apps and minimized-window thumbnails (issue #22,
  first stage). It clears on window activation/closure and follows Windows' badge
  preference live. Updates reuse visuals without rebuilding the dock, additional
  polling, notification-content access, or invented unread-message counts.
- Fixed (issue #25): an uninstalled app could stay in Recent Apps with no way
  to remove it. Recent apps that no longer exist now leave the dock on their
  own, as pinned ones already did, and clicking one that was just uninstalled
  removes it instead of failing. A recent app's menu also has "Remove from
  Dock", to dismiss it while recent apps stay on; it comes back the next time
  you open and close it.
- Fixed: a Logitech mouse on a receiver (reported with a G305 on its LIGHTSPEED
  receiver) did not show its battery in the menu bar, or showed it only for a
  moment. The mouse sleeps a few seconds after it stops moving and then does not
  answer, and every check dropped it. A device behind a receiver now keeps its
  last reading for 30 minutes while it sleeps, as Logitech's own tools do, and
  each request waits longer for a reply over the radio. Unplugging the
  receiver still removes it at once.
- OpenCode shows only measured Go quotas and their reset times, including the
  monthly window. Zen's local spending estimate and balance link are removed,
  together with the history queries and bundled SQLite dependency. A Zen-only
  connection shows no OpenCode indicator; missing quota data never becomes 0%.
- Fixed OpenCode Go account discovery: read its `opencode-go` credential, respect
  `XDG_DATA_HOME`, and fall back from an empty environment key to the saved login.
  Only saved Go keys or an explicit environment key are used for quota requests;
  saved Zen keys are not queried.
- Fixed a blocking "Ordinal 381 Not Found" system dialog when launching applications
  with Uninstall Tool (`utshellext.dll`) or other third-party shell extensions installed
  (issue #23). `muelle.exe` now embeds an application manifest declaring a dependency on
  `Microsoft.Windows.Common-Controls` 6.0.0.0 (along with PerMonitorV2 DPI awareness and
  Windows 10/11 compatibility), enabling shell extensions to resolve modern ComCtl32 exports
  such as `LoadIconWithScaleDown`.
- Process-level error mode now suppresses critical-error and file-not-found system message
  boxes (`SEM_FAILCRITICALERRORS | SEM_NOOPENFILEERRORBOX`) across the dock, the one-shot
  shell worker, and application launch, and `ShellExecuteExW` requests `SEE_MASK_FLAG_NO_UI`.
  Faulty or incompatible shell extensions no longer block or delay application opening;
  mandatory UAC elevation prompts remain visible.

### Español

- Una carpeta o un selector de ventanas abierto ya no reenvía al compositor sus
  visuales sin cambios cada 50–60 ms: una vez abierto, solo se redibuja cuando
  cambia el elemento bajo el puntero, así que Windows no compone nada mientras reposa.
- Corregidos casos límite de los popups: las tarjetas de IA caben en la pantalla
  con escala alta, con desplazamiento y botones limitados al área visible. El
  arrastre de volumen se cancela si cambia su posición; los cambios de audio
  reutilizan los datos del sistema y proveedores. Los popups sin espacio para
  su acceso se cierran, actualizar se desactiva mientras está ocupado y los
  errores de lectura multimedia no conservan la pista anterior. Desplazar la
  lista reutiliza visuales GPU, sin sondeo en reposo ni consultas de cuota extra.
- La isla y el popup de música muestran la carátula circular de Windows, con
  una imagen incluida como respaldo. El popup incorpora volumen del sistema y
  silencio: tirador y porcentaje responden al instante, reutilizando sus visuales
  y agrupando las escrituras de audio. Los cambios de porcentaje evitan consultas
  ajenas al audio y redibujar la barra. El arrastre no roba el foco.
- Las previews del Dock y de estilos de isla usan el fondo del monitor actual.
  Muesca y burbuja tienen contenido más claro y la marca de selección queda fuera
  de la imagen. Si el fondo no está disponible, mantienen el fondo ilustrado.
  Se quitan iconos de subopciones y sliders; la estrella de GitHub es amarilla.
- Ajustes incorpora vistas de la posición del Dock, los estilos de isla y la
  velocidad del genio, con selección por teclado, iconos y textos más breves.
  Un enlace fijo al pie del sidebar abre Muelle en GitHub para conocer y apoyar
  el proyecto con una estrella.
- Ajustes → Dock → Posición en la pantalla: Izquierda, Abajo o Derecha, como
  en macOS. Abajo sigue siendo la predeterminada. En un lateral el dock va de
  arriba abajo bajo la barra superior, los iconos crecen y muestran su nombre
  hacia dentro, los menús, grupos y vistas previas se abren junto al icono, el
  genio vuela de lado hacia el dock, el dock oculto sale por su borde lateral
  (en cualquier pantalla) y las ventanas maximizadas terminan a su lado. No hay
  posición arriba: ese borde es de la barra superior.
- Separadas las pruebas manuales de SignPath de las releases y el actualizador.
  La verificación registra el detalle de Windows y el hash, comprueba el firmante
  previsto y exige firmas válidas en ambos modos. La confianza del certificado
  de prueba es temporal y se limita a runners alojados de GitHub.
- Ajustes → Barra superior → Mostrar lo que se reproduce (issue #28). La parte
  de música de la isla no se podía apagar; ahora sí, y si también desactivas el
  uso de IA la barra superior no muestra ninguna isla. Apagado, Muelle deja
  además de seguir las sesiones multimedia. Activado por defecto, como antes.
- Añadido «Finalizar tarea» junto a «Salir» en el menú de una app abierta, también
  dentro de grupos del dock (issue #26). La finalización forzada se ejecuta fuera
  del hilo de interfaz y usa los procesos capturados para ese menú. Se excluyen
  Explorer, procesos críticos/hosts compartidos y procesos sin permisos; cancelar
  el menú no realiza ninguna acción.
- Reforzado «Finalizar tarea» si se cierran o aparecen ventanas mientras el menú
  sigue abierto, también fuera del escritorio que muestra el dock. Se comprueban
  todos los procesos antes de finalizar: una selección antigua se rechaza en vez
  de terminar un proceso en segundo plano o aplicar parcialmente la petición.
- Ajustes → Ventanas → Velocidad del genio (issue #27): Normal, Rápida o Muy
  rápida. Normal es la velocidad de siempre (0,5 s, cercana al Dock de macOS)
  y sigue siendo la predeterminada; Rápida dura 0,35 s y Muy rápida 0,25 s,
  tanto al minimizar como al restaurar. Se aplica al instante a la siguiente
  ventana.
- Añadido un badge rojo persistente para las apps que solicitan atención mediante
  Windows, también en grupos y miniaturas minimizadas (issue #22, primera etapa).
  Se quita al activar/cerrar la ventana y sigue en caliente la preferencia de
  badges de Windows. Se reutilizan los visuales sin reconstruir el dock, sin
  sondeos adicionales, sin leer mensajes y sin inventar contadores de no leídos.
- Corregido (issue #25): una app desinstalada podía quedarse en Apps recientes
  sin forma de quitarla. Las apps recientes que ya no existen salen solas del
  dock, como ya pasaba con las fijadas, y al hacer clic en una recién
  desinstalada se quita en vez de fallar. El menú de una app reciente tiene
  además «Quitar del Dock» para descartarla sin desactivar las recientes;
  vuelve la próxima vez que la abras y la cierres.
- Corregido: un ratón Logitech con receptor (reportado con un G305 y su receptor
  LIGHTSPEED) no mostraba su batería en la barra superior, o solo un momento. El
  ratón se duerme a los pocos segundos de no moverlo y entonces no responde, y
  cada comprobación lo quitaba. Un dispositivo tras receptor conserva ahora su
  última lectura 30 minutos mientras duerme, como las herramientas de Logitech, y
  cada petición espera más la respuesta por radio. Quitar el
  receptor lo sigue borrando al instante.
- Corregido un diálogo de error bloqueante ("No se encuentra el ordinal 381") al abrir
  aplicaciones con Uninstall Tool (`utshellext.dll`) u otras extensiones del shell de
  terceros instaladas (issue #23). `muelle.exe` ahora incrusta un manifiesto de aplicación
  que declara la dependencia de `Microsoft.Windows.Common-Controls` 6.0.0.0 (junto con
  reconocimiento DPI PerMonitorV2 y compatibilidad con Windows 10/11), permitiendo a las
  extensiones resolver funciones modernas de ComCtl32 como `LoadIconWithScaleDown`.
- El modo de error del proceso ahora suprime los cuadros de diálogo de errores críticos
  del sistema (`SEM_FAILCRITICALERRORS | SEM_NOOPENFILEERRORBOX`) en el dock, el proceso
  auxiliar del shell y el lanzador, y `ShellExecuteExW` usa `SEE_MASK_FLAG_NO_UI`. Las
  extensiones del shell defectuosas o incompatibles ya no bloquean ni retrasan la apertura
  de aplicaciones; las solicitudes de elevación UAC se mantienen visibles.
- WinGet manifests now use `/S` for both unattended modes and declare the
  Visual C++ x64 and WebView2 runtime dependencies. This addresses first-install
  UI and missing-runtime risks; Microsoft installation revalidation is pending.

### Español

- Corregida la detección de cuentas OpenCode Go: se lee la credencial `opencode-go`,
  se respeta `XDG_DATA_HOME` y una variable de clave vacía permite usar la sesión
  guardada. Las consultas usan únicamente la clave guardada de Go o una clave
  explícita de entorno; no se consulta con claves guardadas de Zen.
- OpenCode muestra solo cuotas medidas de Go y sus reinicios, incluido el mes.
  Se retiran el gasto local de Zen y el enlace al saldo, las consultas al historial
  y la dependencia SQLite. Una conexión solo Zen no muestra el indicador de
  OpenCode; la ausencia de cuotas nunca se convierte en 0 %.
- Los manifiestos de WinGet usan `/S` en ambos modos desatendidos y declaran
  las dependencias de Visual C++ x64 y WebView2. Se corrigen riesgos de interfaz
  en la primera instalación y de runtimes ausentes; falta revalidar con Microsoft.

## [0.1.17]

### English

- Added Google Search Console ownership verification to the website.
- Automated WinGet manifest generation and submission for the first package and
  future stable releases, with manual retries, native validation, final installer
  checksum checks, duplicate detection and explicit missing-token failures.
- Added bounded graphics-device recovery and recovery of an existing dock when
  Muelle is opened again. The watchdog closes the old instance before restarting;
  a blocked recovery close has an eight-second deadline. Repeated device loss
  within the first minute after recovery stops automatic restarts and restores
  the Windows taskbar. Graphics health reuses the existing watchdog heartbeat.
- An error updating the top bar no longer prevents the dock from refreshing or
  returning after full-screen mode.
- Added read-only USB adapters for SteelSeries Nova 5/5X and more Nova 7/7P
  variants, Logitech G PRO X 2 (Centurion), selected G PRO/G533 HID++ variants,
  HyperX Cloud Alpha Wireless and Kingston Cloud II Wireless. Voltage-only and
  discrete readings remain unknown; HP/DTS Cloud II revisions with a reported
  connection-query side effect are excluded. Physical validation is pending.
- Added Logitech Lightspeed and selected Nano receiver IDs, including the G305's
  C53F, and HID++ Battery Status 1000 reads. Short and long report collections are
  now queried together once per receiver. The 60-second interval and opt-in
  setting remain; physical validation of the expanded coverage is pending.
- Fixed three Clippy violations in the accessory diagnostic's serialization tests.
  Tag releases now run the full CI checks before building and signing the installer.

### Español

- Añadida la verificación de propiedad de Google Search Console en la web.
- Automatizada la generación y el envío de manifiestos de WinGet para la primera
  publicación y las próximas releases estables, con reintentos manuales, validación
  nativa, comprobación del hash final, detección de duplicados y error si falta el token.
- Añadida recuperación limitada ante pérdida del dispositivo gráfico y al abrir
  Muelle de nuevo cuando ya existe una instancia. El guardián cierra la anterior
  antes de reiniciarla; si el cierre de recuperación se bloquea, tiene un plazo de
  ocho segundos. Un nuevo fallo gráfico durante el primer minuto tras recuperar
  detiene los reinicios automáticos y devuelve la barra de Windows. La revisión
  gráfica aprovecha la comprobación de salud que ya hacía el guardián.
- Un error al actualizar la barra superior ya no impide actualizar el dock ni
  hacerlo reaparecer al salir de pantalla completa.
- Añadidos adaptadores USB de lectura para SteelSeries Nova 5/5X y más variantes
  Nova 7/7P, Logitech G PRO X 2 (Centurion), variantes G PRO/G533 HID++, HyperX
  Cloud Alpha Wireless y Cloud II Wireless Kingston. Voltajes y niveles discretos
  siguen sin porcentaje; se excluyen revisiones HP/DTS de Cloud II cuya consulta
  de conexión tiene un efecto secundario documentado. Falta validación física.
- Añadidos receptores Logitech Lightspeed y Nano identificados, incluido C53F del
  G305, y lectura de batería HID++ 1000. Las colecciones de informes cortos y largos
  se consultan juntas una sola vez por receptor. Se mantienen los 60 segundos y
  la activación opcional; la ampliación queda pendiente de validación física.
- Corregidos tres errores de Clippy en las pruebas de serialización del diagnóstico
  de accesorios. Las releases por etiqueta ejecutan ahora todos los controles de CI
  antes de compilar y firmar el instalador.

## [0.1.16]

### English

- Initial automatic USB battery adapters for allowlisted Logitech Unifying/Bolt
  receivers and SteelSeries Nova 7 variants. Queries run in disposable processes,
  pause with the hidden menu bar and use a 60-second interval with error backoff.
  Approximate levels stay unknown. Physical validation is still pending; radio
  link changes may take until the next query to appear.
- Optional mouse/headset battery indicators in Settings → Menu bar, off by default.
  Enabling them detects connected accessories automatically; missing battery data
  displays a dash. Disabling them stops the isolated reader and all accessory
  queries. The landing's Settings demo includes the switch and inline indicators.
  Hardware compatibility still needs validation.
- The menu bar now follows Windows' Battery percentage setting, showing the
  charge next to the battery icon when enabled. Preference changes apply
  without restarting Muelle, through registry notifications rather than polling.
- Fixed icons remaining over the desktop after dragging an app out of a dock
  group. Drag tracking now recovers missed pointer messages without taking
  focus, stops on release or Escape, and rejects late clicks after cancellation.
- Grouping now requires dropping over the target icon vertically as well as
  horizontally. Recovered or collapsed groups no longer duplicate pinned apps
  in recent apps.
- Fixed (issue #15): the Recycle Bin could keep its full icon after being
  emptied, even after restarting Muelle. Right after a change, Explorer may
  still draw the previous state, and that icon was cached for the day under
  the other state. The empty and full icons now come from where Windows names
  them (`DefaultIcon`, including an icon you chose in Desktop icon settings),
  and wrongly cached ones are replaced on their own.

### Español

- Adaptadores USB iniciales para receptores Logitech Unifying/Bolt y variantes
  SteelSeries Nova 7 identificadas. Consultas en procesos desechables, pausadas
  con la barra oculta, con intervalo de 60 segundos y espera tras errores.
  Los niveles aproximados siguen sin porcentaje. Falta validación física; los
  cambios del enlace radio pueden tardar hasta la consulta siguiente.
- Indicadores opcionales de batería del ratón y auriculares en Ajustes → Barra
  superior, desactivados por defecto. Al activarlos se detectan los accesorios
  conectados automáticamente; un guion indica batería no disponible. Desactivarlos
  termina el lector aislado y todas las consultas de accesorios. La demo de Ajustes
  de la landing incluye el interruptor y los indicadores en la barra.
  La compatibilidad con hardware real queda pendiente de validar.
- La barra superior respeta la opción Porcentaje de batería de Windows y
  muestra la carga junto al icono cuando está activada. Los cambios se aplican
  sin reiniciar Muelle, mediante notificaciones del registro, sin sondeo.
- Corregido el icono que quedaba flotando sobre el escritorio al sacar una app
  de un grupo del dock. El arrastre recupera mensajes del puntero perdidos sin
  tomar el foco, termina al soltar o pulsar Escape y descarta clics tardíos tras
  una cancelación.
- Agrupar requiere soltar sobre el icono también en vertical. Recuperar o
  reducir un grupo ya no duplica apps fijadas en las apps recientes.
- Corregido (issue #15): la Papelera podía seguir con el icono de llena tras
  vaciarla, incluso al reiniciar Muelle. Justo después de un cambio, Explorer
  puede dibujar aún el estado anterior, y ese icono se guardaba en caché todo
  el día bajo el otro estado. Los iconos de vacía y llena se leen ahora de
  donde Windows los define (`DefaultIcon`, incluido un icono elegido en la
  configuración de iconos del escritorio), y los guardados mal se reemplazan solos.

## [0.1.15]

### English

- Dragging apps out of the dock or a group now completes or cancels reliably
  even when a non-activating window misses mouse input outside its bounds.
  Press Escape to cancel a drag.
- Dock groups: drag a pinned app onto the middle of another one (a blue frame
  shows it) to put both in a group that takes a single place in the dock;
  drop more apps on the group to add them. A group shows its first apps'
  icons on a framed tile, and lists their names on hover. Clicking it fans
  its apps out above it (a grid when there are many); drag one out of the
  fan to take it out of the group, into the dock where it is dropped.
  Right-click a group to ungroup it.
- Shortcuts folder: choose a folder in Settings → Dock and it shows at the
  right of the dock. Clicking it opens its contents as a menu, as a Windows 10
  taskbar toolbar did: folders first, each one a submenu, then files, with
  Explorer's names and icons; choosing an item opens it. Right-click it to
  open the folder, change it or remove it.
- French: the dock, Settings and the installer are now also in French. Choose
  it in Settings → System, or leave Automatic to follow Windows. A language
  Muelle does not know in the settings file now reads as Automatic instead of
  making the file invalid.
- Mascot showcase: the website now previews the crab's reactions to AI limits,
  charging and energy saver, and the hero crab moves between the Notes window
  and dock. Choose a moment to play its scene or let the preview run; reduced
  motion is respected.
- Apps that showed a blank page instead of their icon now show it, as on the
  taskbar: LibreOffice (its windows belong to `soffice.bin`; the dock now
  shows LibreOffice Calc, Writer… with their names and icons), and programs
  whose icon the Windows shell cannot draw although it is valid (one made
  only of PNG images, as some Electron tools write). Icons are read again
  once after updating.

### Español

- Arrastrar apps fuera del dock o de un grupo ahora termina o se cancela de
  forma fiable aunque una ventana que no toma el foco pierda los eventos del
  mouse fuera de sus límites. Pulsa Esc para cancelar el arrastre.
- Grupos en el dock: arrastra una app fijada al centro de otra (un marco azul
  lo indica) para reunirlas en un grupo que ocupa un solo lugar en el dock;
  suelta más apps sobre el grupo para añadirlas. Un grupo muestra los iconos
  de sus primeras apps en un mosaico enmarcado, y sus nombres al pasar el
  puntero. Al hacer clic se despliegan en abanico encima (en cuadrícula si son
  muchas); arrastra una fuera del abanico para sacarla del grupo, al lugar del
  dock donde la sueltes. Clic derecho en un grupo para desagruparlo.
- Carpeta de accesos directos: elige una carpeta en Ajustes → Dock y aparece
  a la derecha del dock. Al hacer clic, su contenido se abre como un menú,
  como una barra de herramientas de la barra de tareas de Windows 10: primero
  las carpetas, cada una un submenú, luego los archivos, con los nombres e
  iconos del Explorador; al elegir un elemento se abre. Clic derecho para
  abrir la carpeta, cambiarla o quitarla.
- Francés: el dock, Ajustes y el instalador también están en francés.
  Elígelo en Ajustes → Sistema, o deja Automático para seguir a Windows. Un
  idioma que Muelle no conoce en el archivo de ajustes ahora se lee como
  Automático en lugar de invalidar el archivo.
- Vista previa de la mascota: la web muestra las reacciones del cangrejo ante
  los límites de IA, la carga y el ahorro de energía; además, en la portada se
  mueve entre la ventana de Notas y el dock. Elige un momento para ver su escena
  o deja que la vista previa avance; se respeta la opción de reducir movimiento.
- Las apps que mostraban una página en blanco en lugar de su icono ahora lo
  muestran, como en la barra de tareas: LibreOffice (sus ventanas pertenecen
  a `soffice.bin`; el dock ahora muestra LibreOffice Calc, Writer… con sus
  nombres e iconos) y los programas cuyo icono el shell de Windows no sabe
  dibujar aunque sea válido (uno hecho solo de imágenes PNG, como escriben
  algunas herramientas de Electron). Los iconos se vuelven a leer una vez
  tras actualizar.

## [0.1.14]

### English

- Clicking an app whose minimized window is still reported as foreground now
  restores it on the first click, including with one app open and minimized
  previews disabled (#12). File drag-hover uses the same native-state check.

- Automatic startup retries up to three times after a failed launch. Existing
  enabled tasks receive the recovery policy without enabling disabled tasks or
  changing the installation they launch. Settings checks the real registration.
- If Explorer has not created its taskbar yet, Muelle retries taking it over
  without blocking the interface or saving a false original taskbar setting.
- Startup failures before graphics initialization are now recorded in the log.
- Dock window previews keep their positions when switching or minimizing
  windows. Newly discovered windows append; closed windows are removed. Normal
  icon activation continues to use the most recently used window.

### Español

- Pulsar el icono de una app minimizada que Windows aún indica como activa
  ahora la restaura al primer clic, incluso con una sola app abierta y las
  miniaturas de minimizadas desactivadas (#12). El arrastre sobre un icono
  utiliza la misma comprobación del estado real de la ventana.

- El inicio automático reintenta hasta tres veces si falla el arranque. Las
  tareas activadas reciben esta recuperación sin reactivar tareas deshabilitadas
  ni cambiar la instalación que ejecutan. Ajustes consulta el registro real.
- Si Explorer todavía no ha creado su barra, Muelle vuelve a intentar ocultarla
  sin bloquear la interfaz ni guardar un estado original incorrecto.
- El registro también recoge fallos anteriores a la inicialización gráfica.

- Las previsualizaciones del dock conservan su posición al cambiar de ventana
  o minimizarla. Las ventanas nuevas se añaden al final y las cerradas se retiran.
  El clic normal del icono sigue recuperando la ventana usada más recientemente.

## [0.1.13]

### English

- The menu bar's keyboard indicator opens a themed layout menu with the
  current keyboard marked and a link to Windows language settings. Changes
  are requested for the original typing window instead of simulating Win+Space.
- Changing Muelle's language refreshes menu bar text even when its data has
  not changed. Menu bar controls retain the standard arrow cursor.
- Menus return focus after a selection without overriding another app the
  user switched to while dismissing them. Auto-hide keeps the menu bar open
  while its keyboard selector is in use.

- With auto-hide enabled, rest the pointer at a display's bottom edge to
  bring the Dock to that display (#9, #11).
- Menu bar redraws no longer cancel a pending top-edge reveal (#10).
- Screen-edge detection reads the cursor on a dedicated timer thread while
  auto-hide is active, including when the cursor is already at the edge.
- Auto-hidden menu bars verify the cursor position before closing on
  mouse-leave notifications, with a pointer check only while the bar is revealed.
- The menu bar reveals after a shorter edge dwell and slides/fades in and
  out using the Windows compositor. Returning during its exit reverses the
  transition; Windows' disabled animation setting is respected.
- Show/hide transitions wait for compositor completion and keep hidden content
  transparent, preventing cached-frame flashes. Auto-hide also applies before
  the menu bar's first frame at startup.
- Closing a dock context menu resets hover and resumes auto-hide when the
  pointer is outside the dock. File drags keep the dock open.
- Dock and Settings writes are serialized. Changing a preference preserves
  recent pin changes and the dock's latest auto-hide setting. Closing
  Settings waits for pending edits to be saved.
- Taking over the Windows taskbar after resume or an Explorer restart runs
  in the background, as it does at startup.

### Español

- El indicador de teclado de la barra abre un menú con el estilo de Muelle,
  marca el teclado activo y permite abrir los ajustes de idioma de Windows.
  El cambio se solicita a la ventana donde se escribía, sin simular Win+Espacio.
- Cambiar el idioma de Muelle actualiza los textos de la barra aunque no
  cambien sus datos. Los controles de la barra mantienen el cursor de flecha.
- Los menús devuelven el foco tras una selección sin imponerse a otra app
  elegida al cerrarlos. La barra permanece visible mientras se usa su
  selector de teclado, incluso con ocultación automática.

- Con la ocultación automática activada, deja el puntero en el borde inferior
  de una pantalla para mostrar el Dock allí (#9, #11).
- Actualizar la barra superior ya no cancela su aparición al dejar el puntero
  en el borde (#10).
- La detección del borde consulta el puntero desde un hilo con temporizador
  mientras está activa la ocultación automática, incluso si ya está en el borde.
- Los avisos de salida de la barra superior verifican la posición real del
  puntero antes de cerrarla, con una comprobación solo mientras está desplegada.
- La barra aparece con una espera menor en el borde y transiciones de
  deslizamiento y opacidad mediante el compositor de Windows. Volver durante
  la salida la invierte; respeta la desactivación de animaciones de Windows.
- La salida espera a que termine realmente la animación del compositor y el
  contenido permanece transparente al ocultarse, evitando destellos de fotogramas
  anteriores. La auto-ocultación se aplica desde el primer fotograma al iniciar.
- Al cerrar un menú contextual fuera del dock se restablece el puntero y
  vuelve a funcionar la ocultación automática. Al arrastrar archivos, el
  dock permanece abierto.
- El dock y Ajustes guardan por turnos. Cambiar una preferencia conserva
  los pines y el estado de ocultación más recientes. Ajustes guarda los
  cambios pendientes antes de cerrarse.
- Recuperar la barra de tareas tras reanudar Windows o reiniciar el
  Explorador se ejecuta en segundo plano, igual que en el inicio.

## [0.1.12]

### English

- Unplugging the charger now plays a short mascot reaction above the dock,
  including when unplugging also enables energy saver. It replaces an ongoing
  charging reaction and temporarily reveals an auto-hidden dock.
- The first interactive installation opens Muelle Settings when it completes.

### Español

- Al desconectar el cargador, la mascota también aparece sobre el dock,
  incluso si se activa el ahorro de energía a la vez. Sustituye la reacción
  de carga si todavía está en curso y muestra temporalmente el dock oculto.
- La primera instalación interactiva abre Ajustes de Muelle al terminar.

## [0.1.11]

### English

- Removed the manual option to import apps pinned to the Windows taskbar from
  the dock's context menu. Changes to Windows taskbar pins still sync
  automatically.
- Clicking an app while a shell flyout has focus accepts native pointer
  activation before opening it. Minimized windows are restored even if the
  subsequent foreground request is refused. Hidden stale windows are skipped.
- Dock button clicks resolve the current pointer position instead of relying
  on a potentially coalesced mouse-move event.
- Minimization flights keep their capture when Windows focuses the next app.
  Deferred restores still cancel when the user switches to a different app.
- The mascot respects the Windows animation preference and stops when
  disabled, entering full screen or changing display geometry. Initial
  power notifications establish a baseline. Power acts start after the
  dock refresh, and hover reactions preserve the act's exit animation.
  Failed creation no longer reveals an auto-hidden dock or consumes the
  charging cooldown. AI quota cues ignore failed or older measurements
  and comparisons between different quota windows.
- Energy-saver notifications now update the dock and menu bar directly from
  the state sent by Windows. Standard and high-savings modes both disable
  glass, and turning the saver off restores the transparency preference.
- Muelle uses an interactive logon task to avoid Windows' discretionary delay
  of `Run` entries. Windows still controls when the process can start.
  Registration uses the Task Scheduler API with normal priority, battery
  support and a `Run` fallback. Enabled registrations migrate only for the
  matching installation. Migration and Settings changes are serialized,
  and task-removal failures are reported.
- Logon tasks use the account's SID, which survives account renames.
  Changes to autostart run off the Settings UI thread.
- Fixed: after turning the PC on, the dock and the menu bar could stay hidden
  and the Windows taskbar showed instead. Right after signing in, the window
  in front is often a hidden shell window the size of the screen (Start,
  Search or the text input host), and the dock took it for a full-screen app.
  Hidden and cloaked windows no longer count as full screen.
- Diagnostics are written off the UI thread through a bounded queue.
  `%LOCALAPPDATA%\Muelle\muelle.log` and its rotated backup each hold up to
  256 KB. The log records errors, full-screen transitions and initialization
  time measured from entering the dock initialization routine.

### Español

- Se eliminó del menú contextual del dock la opción manual para añadir las
  apps fijadas en la barra de tareas de Windows. Los cambios en esos pines
  siguen sincronizándose automáticamente.
- Al pulsar una app mientras un panel del sistema conserva el foco, el dock
  acepta la activación nativa del clic antes de abrirla. Las ventanas
  minimizadas se restauran aunque se rechace la petición posterior de foco.
  Las ventanas ocultas que hayan quedado en la lista se descartan.
- Los clics del dock consultan la posición actual del puntero, evitando usar
  el icono de un movimiento anterior cuando Windows agrupa eventos del ratón.
- El efecto de minimización conserva la captura cuando Windows enfoca la
  siguiente app. Las restauraciones aplazadas se cancelan si el usuario
  cambia a otra aplicación.
- La mascota respeta la opción de animaciones de Windows y se cancela al
  desactivarla, entrar en pantalla completa o cambiar la geometría de pantalla.
  Los avisos iniciales de energía establecen el estado de referencia.
  Sus escenas comienzan después de actualizar el dock y las reacciones al
  puntero conservan la animación de salida. Un fallo al crearla ya no revela
  el dock oculto ni consume la espera entre avisos del cargador. Los avisos
  de IA descartan lecturas fallidas, antiguas o de ventanas de cuota distintas.
- Las notificaciones de ahorro de energía actualizan el dock y la barra
  superior con el estado enviado por Windows. Tanto el modo estándar como
  el ahorro máximo desactivan el cristal. Al desactivarlos, se recupera la
  preferencia de transparencia del sistema.
- Muelle usa una tarea de inicio de sesión interactiva para evitar el retraso
  que Windows puede aplicar a las entradas `Run`. Windows sigue decidiendo
  cuándo puede arrancar el proceso. La tarea se registra con la API del
  Programador, prioridad normal, soporte para batería y respaldo mediante
  `Run`. Se migran los registros activos de la misma instalación. Los cambios
  desde Ajustes y la migración se ejecutan de forma serializada y los errores
  al eliminar tareas se comunican.
- Las tareas usan el SID de la cuenta, que se conserva al cambiar su nombre.
  Cambiar el inicio automático se ejecuta fuera del hilo de Ajustes.
- Corregido: al encender el PC, el dock y la barra superior podían quedarse
  ocultos y se veía la barra de tareas de Windows. Justo al iniciar sesión, la
  ventana al frente suele ser una ventana oculta del shell del tamaño de la
  pantalla (Inicio, Búsqueda o el host de entrada de texto), y el dock la
  tomaba por una app a pantalla completa. Las ventanas ocultas ya no cuentan.
- El registro de diagnóstico se escribe fuera del hilo de la interfaz mediante
  una cola acotada. `%LOCALAPPDATA%\Muelle\muelle.log` y su copia anterior
  ocupan hasta 256 KB cada uno. Guarda errores, cambios de pantalla completa
  y el tiempo medido desde que comienza la inicialización del dock.

## [0.1.10]

### English

- Right-clicking an empty area of the dock now opens Task Manager or Taskbar
  settings.
- Apps with multiple windows have a dedicated preview picker with more
  reliable hover and foreground handling.
- The Genie effect follows Windows' "Animation effects" setting, which
  "Adjust for best performance" also turns off, and did so silently: the
  switch in Settings stayed on and nothing happened. Settings now says when
  Windows animations are off and opens the right Windows page to turn them on.
- A pixel crab comes out for moments worth it, and only then: it hops with a
  heart under an AI provider whose limit just reset, trembles with a drop
  past 90 %, falls asleep at 100 %, scurries along the dock when the charger
  is plugged in, and dozes off on it when energy saver starts. Hover over it
  and it reacts. An auto-hidden dock comes up for the moment, as the macOS
  Dock does. While no crab is out it costs nothing; its acts run in the system
  compositor. It can be turned off in Settings → Dock.
- Fixed (issue #8): apps pinned from a Windows shortcut with arguments, such
  as `wscript.exe "script.vbs"`, a browser profile or a web app, opened the
  program alone. They now open through their shortcut, exactly as from
  Explorer or the taskbar, and show the shortcut's name and icon. A shortcut
  dropped on the dock is kept in `%APPDATA%\Muelle\Pins`, so the pin survives
  deleting the original; shortcuts to scripts or documents can be pinned too.
- Dragging a file over the dock reads a dropped shortcut once, not on every
  mouse move.

### Español

- Al hacer clic derecho en un espacio vacío del dock, ahora puedes abrir el
  Administrador de tareas o la configuración de la barra de tareas.
- Las apps con varias ventanas tienen un selector de vistas previas propio,
  con un manejo más fiable del puntero y de la ventana en primer plano.
- El efecto genio sigue el ajuste «Efectos de animación» de Windows, que también
  apaga «Ajustar para obtener el mejor rendimiento», y lo hacía en silencio: el
  interruptor de Ajustes seguía activo y no pasaba nada. Ahora Ajustes avisa
  cuando las animaciones de Windows están desactivadas y abre la página de
  Windows correcta para activarlas.
- Un cangrejo pixelado aparece en los momentos que lo merecen, y solo
  entonces: salta con un corazón bajo el proveedor de IA cuyo límite se acaba
  de reiniciar, tiembla con una gota al pasar del 90 %, se duerme al llegar al
  100 %, cruza el dock corriendo al enchufar el cargador y se echa una siesta
  encima al activarse el ahorro de energía. Si pasas el puntero por encima,
  reacciona. El dock oculto sube durante ese momento, como hace el Dock de
  macOS. Mientras no hay cangrejo no consume nada; sus escenas las ejecuta el
  compositor del sistema. Se desactiva en Ajustes → Dock.
- Corregido (issue #8): las apps fijadas desde un acceso directo de Windows con
  argumentos, como `wscript.exe "script.vbs"`, un perfil de navegador o una
  app web, abrían solo el programa. Ahora se abren a través de su acceso
  directo, igual que desde el Explorador o la barra de tareas, y muestran su
  nombre e icono. Un acceso directo soltado en el dock se guarda en
  `%APPDATA%\Muelle\Pins`, así que la app fijada sigue funcionando aunque se
  borre el original; también se pueden fijar accesos a scripts o documentos.
- Al arrastrar un archivo sobre el dock, un acceso directo se lee una sola vez,
  no en cada movimiento del ratón.

## [0.1.9]

### English

- Fixed: bringing back a minimized app from the dock could leave its window
  behind the one in front, as if it had closed again (Warp, for one). Since
  0.1.8 the dock restored the window without taking the focus first, and
  Windows then places it behind the active window.
- GitHub Copilot usage was removed from the menu bar island. Its sign-in is
  only stored encrypted, and decrypting another app's secrets is what made
  antivirus programs flag Muelle; Muelle no longer reads the Windows
  Credential Manager either.
- Fixed: some antivirus programs flagged Muelle 0.1.6–0.1.8 as a trojan and
  deleted it, often right after updating. Two things looked like malware: to
  show GitHub Copilot and Cursor usage, Muelle decrypted VS Code's stored
  secrets and read Cursor's database (what password stealers do), and since
  0.1.7 it set itself up to start with Windows by running `schtasks.exe`
  hidden. Muelle no longer does either: it starts from the usual `Run`
  registry entry (an existing startup task is moved there once), Copilot
  usage comes only from the Copilot CLI sign-in or `GH_TOKEN`/`GITHUB_TOKEN`,
  and Cursor usage was removed. The dock is also 28% smaller.
- Fixed: after choosing an item in the dock's menu (Muelle Settings, for
  one), the dock could stay magnified and stop reacting to the pointer.
- Alt+Tab: the hidden dock shows only for Alt+Tab, no longer for Task View,
  whose virtual desktops it covered at the bottom of the screen; and it no
  longer flashes for a moment after cancelling Alt+Tab with Esc.
- Alt+Tab: moving the mouse or clicking an empty spot no longer stops the
  dock's magnifier from following the selection, and closing a window from
  the switcher keeps it on the right app. Only the arrow keys, which move the
  selection in ways Muelle cannot see, make it step aside.
- Automatic updates: once a day, a couple of minutes after you turn on the
  computer (or every 24 hours if it stays on), Muelle installs new versions by
  itself; the dock restarts in a moment. Never while an app is full screen. It can be turned off in Settings → System → "Install
  updates automatically". The dock itself still never uses the network.
- Windows 10: the menu bar no longer shows a Widgets button, which Windows
  10 does not have; it opened Windows Ink instead.
- Glass follows energy saver: turning it on or off (by hand or at low battery)
  switches the dock, the menu bar and the dock menu between glass and solid
  at once.

### Español

- Corregido: al recuperar una app minimizada desde el dock, su ventana podía
  quedar detrás de la que estaba delante, como si se hubiera cerrado otra vez
  (Warp, por ejemplo). Desde la 0.1.8 el dock restauraba la ventana sin tomar
  antes el foco, y Windows la coloca entonces detrás de la ventana activa.
- Se quitó el uso de GitHub Copilot de la isla de la barra superior. Su sesión
  solo se guarda cifrada, y descifrar los secretos de otra app es lo que hacía
  que los antivirus marcaran Muelle; Muelle tampoco lee ya el Administrador de
  credenciales de Windows.
- Corregido: algunos antivirus marcaban Muelle 0.1.6–0.1.8 como troyano y lo
  borraban, a menudo justo al actualizar. Dos cosas parecían malware: para
  mostrar el uso de GitHub Copilot y Cursor, Muelle descifraba los secretos
  guardados de VS Code y leía la base de datos de Cursor (lo que hacen los
  ladrones de contraseñas), y desde la 0.1.7 se configuraba para iniciar con
  Windows ejecutando `schtasks.exe` oculto. Muelle ya no hace ninguna de las
  dos: arranca desde la entrada habitual `Run` del registro (una tarea de
  inicio existente se traslada ahí una vez), el uso de Copilot sale solo de la
  sesión de Copilot CLI o de `GH_TOKEN`/`GITHUB_TOKEN`, y se quitó el uso de
  Cursor. Además, el dock ocupa un 28 % menos.
- Corregido: tras elegir una opción del menú del dock (por ejemplo, Ajustes
  de Muelle), el dock podía quedarse ampliado y dejar de responder al puntero.
- Alt+Tab: el dock oculto aparece solo con Alt+Tab, ya no con la Vista de
  tareas, cuyos escritorios virtuales tapaba abajo; y ya no parpadea un
  momento después de cancelar Alt+Tab con Esc.
- Alt+Tab: mover el ratón o hacer clic en un hueco ya no impide que la lupa
  del dock siga la selección, y cerrar una ventana desde el selector la
  mantiene en la app correcta. Solo las flechas, que mueven la selección de
  formas que Muelle no ve, hacen que se aparte.
- Actualizaciones automáticas: una vez al día, un par de minutos después de
  encender el ordenador (o cada 24 horas si sigue encendido), Muelle instala
  las versiones nuevas por sí solo; el dock se reinicia en un momento. Nunca
  con una app a pantalla completa. Se puede desactivar en Ajustes →
  Sistema → «Instalar actualizaciones automáticamente». El dock en sí sigue
  sin usar la red.
- Windows 10: la barra superior ya no muestra un botón de Widgets, que Windows
  10 no tiene; abría Windows Ink en su lugar.
- El cristal sigue al ahorro de energía: al activarlo o desactivarlo (a mano o
  con batería baja), el dock, la barra superior y el menú del dock cambian
  entre cristal y sólido al momento.

## [0.1.8]

### English

- Opening apps and shell file operations run in temporary helper processes so
  slow shell handlers and native progress dialogs keep the dock responsive.
  Transfers run in order; ordinary launch helpers time out after 30 seconds,
  while file operations and administrator launches keep their native user controls.
- Recycle Bin notifications share one drive scan at a time, preserving changes
  that arrive during a scan without starting overlapping disk queries.
- Shell icons and app names load in the background through a bounded queue,
  keeping the dock responsive while the shell is slow. Repeated requests share
  the same load, and unused pixel buffers are released.
- Minimize animations prepare restore images off the UI thread and reuse
  thumbnail dimensions between window events. Batch minimization starts one
  capture; a stalled capture no longer keeps an overlay and frame loop alive.
- Drag and drop into apps: hold a file (or text, or an image) over an open
  app in the dock and its window comes to the front, so you can drop it there,
  as with the Windows taskbar. Passing over icons does not switch windows.
- Fixed: with "Automatically hide and show the menu bar" on, the bar covered the
  minimize, maximize and close buttons of maximized windows and took clicks
  meant for browser tabs at the top edge. The hidden bar no longer keeps any
  window on screen; it appears after the pointer rests briefly on the top
  edge, and never over a window's title-bar buttons.
- The top-right corner of the menu bar no longer shows the desktop: throwing
  the pointer there to close a window minimized everything. "Show Desktop"
  remains in the dock menu.
- Fixed: clicking the menu bar's "^" again left the hidden-icons popup open
  and moved the pointer to its first icon. The second click now closes it.
- The dock's menu looks like a macOS menu: frosted glass in the light or dark
  theme, compact rows and the selection in your Windows accent color. It
  works fully from the keyboard; with a screen reader or high contrast on,
  the native Windows menu is used instead.
- An auto-hidden dock shows while Alt+Tab (or Task View) is open, so the
  open apps are in view, and hides again when you let go. As you press Tab,
  the dock magnifies the app of the selected window. Windows does not report
  the selection, so it follows Tab and Shift+Tab; after arrow keys or the
  mouse in the switcher, the magnifier steps aside rather than guess.
- The menu bar no longer shows a location icon. Widgets keeps location in use
  for the weather all the time, and Windows shows no icon for that either.
- Windows 10: apps pinned to the taskbar from the Microsoft Store (Store, Mail
  and others) now come to the dock. Versions before 0.1.7 could not import
  them, and updating did not add them afterwards.

### Español

- Abrir apps y ejecutar operaciones de archivos del shell se hace en procesos
  auxiliares temporales para mantener la respuesta del dock mientras el shell
  tarda o muestra el progreso. Las transferencias se ejecutan en orden; las
  aperturas normales tienen un límite de 30 segundos, mientras las operaciones
  de archivos y las aperturas como administrador conservan sus controles nativos.
- Los avisos de Papelera comparten una sola lectura de discos a la vez y
  conservan los cambios que lleguen durante esa lectura, sin consultas solapadas.
- Los iconos y nombres del shell se cargan en segundo plano con una cola
  limitada para que el dock responda mientras el shell tarda. Las solicitudes
  repetidas comparten la misma carga y se liberan los píxeles que ya no se usan.
- Las animaciones de minimizar preparan la imagen de restauración fuera del
  hilo de interfaz y reutilizan las dimensiones de las miniaturas entre avisos
  de ventanas. Al minimizar en lote se inicia una captura; una captura atascada
  ya no mantiene una vista previa y un ciclo de fotogramas indefinidos.
- Arrastrar y soltar en las apps: mantén un archivo (o texto, o una imagen)
  sobre una app abierta del dock y su ventana pasa al frente para que lo
  sueltes ahí, como con la barra de tareas de Windows. Pasar por encima de los
  iconos no cambia de ventana.
- Corregido: con «Ocultar y mostrar la barra superior automáticamente», la barra tapaba
  los botones de minimizar, maximizar y cerrar de las ventanas maximizadas y
  se quedaba con los clics en las pestañas del navegador del borde superior.
  La barra oculta ya no deja ninguna ventana en pantalla: aparece cuando el
  puntero se detiene un momento en el borde superior, y nunca encima de los
  botones de una ventana.
- La esquina superior derecha de la barra ya no muestra el escritorio: lanzar
  el puntero ahí para cerrar una ventana minimizaba todo. «Mostrar escritorio»
  sigue en el menú del dock.
- Corregido: volver a pulsar «^» en la barra superior dejaba abierto el
  panel de iconos ocultos y movía el puntero a su primer icono. Ahora el
  segundo clic lo cierra.
- El menú del dock se ve como un menú de macOS: cristal esmerilado en tema
  claro u oscuro, filas compactas y la selección en el color de énfasis de
  Windows. Funciona por completo con el teclado; con un lector de pantalla o
  alto contraste activos se usa el menú nativo de Windows.
- El dock oculto aparece mientras Alt+Tab (o la Vista de tareas) está abierto,
  para ver las apps abiertas, y se vuelve a ocultar al soltar. Al pulsar Tab,
  el dock amplía la app de la ventana seleccionada. Windows no informa de la
  selección, así que sigue Tab y Mayús+Tab; si se usan las flechas o el ratón
  en el selector, la lupa se aparta en vez de adivinar.
- La barra superior ya no muestra el icono de ubicación. Widgets mantiene la
  ubicación en uso todo el tiempo para el clima, y Windows tampoco muestra un
  icono por eso.
- Windows 10: las apps de Microsoft Store fijadas en la barra de tareas
  (Store, Correo y otras) ahora llegan al dock. Las versiones anteriores a la
  0.1.7 no podían importarlas, y al actualizar no se añadían después.

## [0.1.7]

### English

- Faster startup: Muelle now uses a Windows sign-in task instead of the Run
  key, and keeps the taskbar hidden when Windows shuts down or restarts.
- Taskbar pins stay in sync with the dock, including changes made while Muelle
  is closed. Imported pins keep their order and include Store apps; removed
  apps no longer remain as broken dock icons.
- The dock menu can import apps pinned to the Windows taskbar. Unchecking
  "Keep in Dock" also unpins the app from the taskbar.
- Middle-click or Shift-click opens another app window; Ctrl+Shift-click or
  the dock menu opens an app as administrator. The menu bar's right edge and
  the dock menu can show the desktop.
- The menu bar shows the active input language and privacy indicators for
  microphone, camera, and location use. Its clock follows time and time-zone
  changes, and switching virtual desktops updates the dock immediately.
- Genie: maximized and snapped windows now fly using the area they occupy on
  screen, without jumping to a different size.

### Español

- Inicio más rápido: Muelle ahora usa una tarea de Windows al iniciar sesión
  en lugar de la clave Run y mantiene oculta la barra de tareas al apagar o
  reiniciar Windows.
- Las apps fijadas en la barra de tareas se sincronizan con el dock, incluso
  si el cambio ocurre mientras Muelle está cerrado. Las apps importadas
  conservan su orden e incluyen las de la Store; las desinstaladas ya no quedan
  como iconos rotos.
- El menú del dock permite importar las apps fijadas en la barra de tareas.
  Desmarcar «Mantener en el Dock» también desancla la app de la barra.
- El clic central o Mayús+clic abre otra ventana; Ctrl+Mayús+clic o el menú del
  dock abre una app como administrador. El borde derecho de la barra superior
  y el menú del dock permiten mostrar el escritorio.
- La barra superior muestra el idioma de entrada activo e indicadores cuando
  se usan el micrófono, la cámara o la ubicación. El reloj sigue los cambios
  de hora y zona horaria, y al cambiar de escritorio virtual el dock se
  actualiza de inmediato.
- Genio: las ventanas maximizadas o acopladas vuelan usando el área que ocupan
  en pantalla, sin saltar a otro tamaño.

## [0.1.6]

### English

- Windows 10 support (version 1903 or later). The dock used to close right
  after starting there. On Windows 10 the dock and menu bar are solid instead
  of glass, since it has no backdrop blur for desktop apps.
- The menu bar's "^" button opens Windows' hidden notification-area icons.
- A curved menu bar island shows usage for Claude, Codex, GitHub Copilot,
  Cursor, OpenCode Go, and Gemini or Antigravity while they are running. It can
  be turned off in Settings → Menu bar.
- Settings has a clearer layout with separate Dock, Windows, Menu bar and
  System sections, and its window can be resized or maximized.
- Minimized windows now fly into their app's dock icon by default. Live
  thumbnails on the right side of the dock remain available as an option.
- The active-app click option was removed: clicking the app in front minimizes
  it, as on the Windows taskbar.
- The dock's Muelle icon is sharper, and the Start button uses the Windows
  logo.
- Settings can turn off automatic update checks. The website adds privacy and
  code-signing policy pages.

### Español

- Soporte para Windows 10 (versión 1903 o posterior). Antes el dock se cerraba
  nada más arrancar ahí. En Windows 10 el dock y la barra superior son sólidos
  en lugar de cristal, porque no ofrece desenfoque de fondo a las apps de
  escritorio.
- El botón «^» de la barra superior abre los iconos ocultos del área de
  notificación de Windows.
- Una isla curva en la barra superior muestra el uso de Claude, Codex, GitHub
  Copilot, Cursor, OpenCode Go y Gemini o Antigravity mientras están abiertos.
  Se puede desactivar en Ajustes → Barra superior.
- Ajustes tiene secciones separadas para Dock, Ventanas, Barra superior y
  Sistema; su ventana se puede redimensionar o maximizar.
- Por defecto, las ventanas minimizadas vuelan hacia el icono de su app en el
  dock. Las miniaturas en vivo a la derecha siguen disponibles como opción.
- Se quitó la opción de clic en la app activa: al hacer clic en la app que está
  delante, se minimiza, como en la barra de Windows.
- El icono de Muelle se ve más nítido en el dock y el botón Inicio usa el logo
  de Windows.
- Ajustes permite desactivar la búsqueda automática de actualizaciones. La web
  incorpora páginas de privacidad y firma de código.

## [0.1.5]

### English

- The dock appears sooner at startup (about 170 ms instead of 260-450 ms).
- Lower idle CPU: windows changing their title (terminals, browsers) no longer
  make the dock re-read every window.
- Genie starts sooner after minimizing: the screen copy no longer waits extra
  frames.
- Fixed: the dock and menu bar could stay black after energy saver; without
  transparency they are now solid gray, as macOS draws them with "Reduce
  transparency".
- Fixed: the menu bar could miss an update and showed no app name until the
  first window switch.
- Menu bar: the battery shows a charging bolt.
- Settings: options that depend on another fold away under it.

### Español

- El dock aparece antes al arrancar (unos 170 ms en lugar de 260-450 ms).
- Menos CPU en reposo: las ventanas que cambian de título (terminales,
  navegadores) ya no hacen que el dock relea todas las ventanas.
- El genio empieza antes al minimizar: la copia de pantalla ya no espera
  fotogramas de más.
- Corregido: el dock y la barra superior podían quedarse negros tras el ahorro
  de energía; sin transparencia ahora son grises sólidos, como macOS con
  «Reducir transparencia».
- Corregido: la barra superior podía perder una actualización y no mostraba el
  nombre de la app hasta el primer cambio de ventana.
- Barra superior: la batería muestra un rayo mientras carga.
- Ajustes: las opciones que dependen de otra se pliegan bajo ella.

## [0.1.4]

### English

- Maintenance release: align Genie default documentation and tests with the
  shipped setting.
- Website: add an Open Graph preview image and document the observed idle
  memory reading.

### Español

- Versión de mantenimiento: alinear la documentación y las pruebas del efecto
  Genio con el ajuste publicado.
- Web: añadir una imagen de vista previa Open Graph y documentar la lectura
  observada de memoria en reposo.

## [0.1.2]

### English

- Updates are announced in Settings: a banner above every section with
  "Update now", "Later" and "What's new", download progress, and a badge on
  System while an update waits.
- Smoother Genie effect: the system compositor now runs the whole animation
  at the display's refresh rate, and it no longer skips its first frames.
- Genie: no more flash when minimizing, and a window restored with Alt+Tab or
  from the app itself animates again the next time it is minimized.
- Fixed: the Dock section of Settings could not scroll to its last options.
- Fixed: opening Settings twice opened two windows; it now brings the open one
  to the front.
- Fixed: with an app running as administrator in front (Task Manager, an admin
  terminal, an installer), the dock's Start button and the menu bar buttons did
  nothing, because Windows drops simulated keys aimed at such apps.

### Español

- Las actualizaciones se anuncian en Ajustes: un aviso encima de cada sección
  con «Actualizar ahora», «Más tarde» y «Novedades», progreso de la descarga y
  una insignia en Sistema mientras haya una pendiente.
- Efecto genio más fluido: el compositor del sistema ejecuta toda la animación
  a la frecuencia del monitor y ya no se salta sus primeros fotogramas.
- Genio: ya no hay destello al minimizar, y una ventana restaurada con Alt+Tab o
  desde la propia app vuelve a animarse la siguiente vez que se minimiza.
- Corregido: la sección Dock de Ajustes no dejaba bajar hasta las últimas opciones.
- Corregido: abrir Ajustes dos veces abría dos ventanas; ahora trae al frente la abierta.
- Corregido: con una app de administrador delante (Administrador de tareas, una
  terminal de administrador, un instalador), el botón Inicio del dock y los botones
  de la barra superior no hacían nada, porque Windows descarta las teclas simuladas
  dirigidas a esas apps.

## [0.1.1]

### English

- Menu bar: network (Wi-Fi strength, Ethernet or offline) and volume, updated
  as they change. Search, Task View and Widgets buttons appear when they are on
  in your Windows taskbar settings.
- Clicking the app that is already in front minimizes it, as the Windows
  taskbar does; click again to bring it back. Settings can switch this to
  "do nothing", as on a Mac.
- Apps opened from the dock come to the front reliably instead of sometimes
  opening behind other windows.
- Minimized apps that run as administrator, such as Task Manager, can be brought
  back from the dock.
- Settings: restore defaults, and options to show open-app indicators, show
  recent apps and animate opening apps.

### Español

- Barra superior: red (intensidad del Wi-Fi, Ethernet o sin conexión) y volumen,
  actualizados al momento. Los botones de búsqueda, Vista de tareas y Widgets
  aparecen si los tienes activados en la barra de tareas de Windows.
- Clic en la app que ya está delante la minimiza, como la barra de Windows; otro
  clic la vuelve a traer. En Ajustes se puede cambiar a «no hacer nada», como en Mac.
- Las apps abiertas desde el dock aparecen delante siempre, en vez de abrirse a
  veces detrás de otras ventanas.
- Las apps minimizadas que se ejecutan como administrador, como el Administrador
  de tareas, se pueden recuperar desde el dock.
- Ajustes: restablecer valores y opciones para mostrar los indicadores de apps
  abiertas, mostrar las apps recientes y animar al abrir apps.

## [0.1.0]

### English

- First release: glass dock with magnification, live minimized-window
  thumbnails, optional Genie effect, menu bar, Settings app in English and
  Spanish, one-step installer and in-app updates.

### Español

- Primera versión: dock de cristal con ampliación, miniaturas en vivo de las
  ventanas minimizadas, efecto genio opcional, barra superior, app de Ajustes en
  español e inglés, instalador de un paso y actualizaciones desde la app.
