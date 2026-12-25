<div align="center">

<img width="50%" alt="Muelle" src="https://github.com/user-attachments/assets/8c715a53-a0df-4780-9dd4-09ce3ccd9043" />

  **Un dock ligero, inspirado en macOS, para Windows 10 y 11.**

  Ampliación suave, miniaturas de ventanas en vivo y un efecto genio opcional al minimizar.

  [English](README.md) · **Español** · [Français](README.fr.md) · [فارسی](README.fa.md) · [Deutsch](README.de.md)
</div>

Muelle sustituye la barra de tareas de Windows por un dock personalizable y una
barra superior opcional al estilo de macOS. Está hecho para Windows 10 y 11 y sigue
en desarrollo activo.

<img width="1919" height="1008" alt="Muelle en Windows 11" src="https://github.com/user-attachments/assets/b6c44203-c425-43fb-adf5-e2edd2f02257" />

## Funciones

- Dock de cristal con ampliación suave de los iconos bajo el cursor.
- Elige en Ajustes → Dock → *Posición en pantalla* si el dock va a la izquierda,
  abajo o a la derecha. Abajo es la posición predeterminada.
- Abrir, fijar, reordenar y gestionar apps, incluidas las recientes y las ventanas abiertas.
- Agrupar apps fijadas en un solo icono del dock: suelta una app sobre otra, haz
  clic en el grupo para desplegar sus apps en abanico y arrastra una fuera del
  abanico para sacarla.
- Las ventanas minimizadas se guardan en el icono de su app con el efecto genio;
  activa Ajustes → Ventanas → *Mostrar ventanas minimizadas* para verlas como
  miniaturas en vivo a la derecha del dock.
- Clic en la app que ya está delante para minimizarla, como en la barra de Windows.
- En Ajustes → Dock → *Apps que se muestran*, muestra las apps de todas las pantallas
  o solo las de cada Dock. Los anclajes siguen disponibles en todas.
- Pasa por una miniatura para inspeccionar la ventana a tamaño real sin activarla.
- Clic derecho en una app para ver su lista de saltos, con iconos, como en la
  barra de Windows: elementos anclados y recientes, sus categorías y sus tareas.
- Arrastrar y soltar archivos sobre apps, Descargas o la Papelera.
- Una carpeta de accesos directos a la derecha del dock: su contenido se abre
  como un menú, con un submenú para cada carpeta, como una barra de
  herramientas de la barra de tareas de Windows 10.
- Visibilidad del dock y de la barra superior: siempre visibles, automática o
  inteligente (se ocultan solo mientras la ventana activa llega debajo).
- Apariencia: seguir a Windows o elegir Claro, Oscuro, Cristal esmerilado,
  Transparente o Liquid Glass; además, una galería con cambio automático opcional.
  Las vistas previas vienen incluidas; Windows alterna los originales descargados sin conexión.
- Monitor del sistema opcional en la barra superior: CPU, memoria y velocidad
  de red.
- Una mascota en pixel art para los momentos que importan: planes de IA,
  batería, red, papelera y un saludo cada día. Elige el cangrejo de Claude, un
  gato, un zorro, un capibara, un mochi o una chica; el recordatorio de
  descanso es opcional y viene desactivado.
- Barras musicales opcionales con niveles recientes de la salida de audio
  predeterminada; sin capturar audio ni consultar en pausa, ocultas o con la salida silenciada.
- Porcentaje de batería de ratones y auriculares compatibles. Se activa en
  Ajustes → Barra superior → *Mostrar batería de accesorios*; viene desactivado.
- Barra superior con la app en primer plano, hora, red, volumen y batería, el idioma
  del teclado, el micrófono/cámara en uso y los iconos ocultos de la bandeja,
  además de los botones de búsqueda y Vista de tareas si están activados en la
  barra de Windows. El botón de Widgets viene desactivado; puedes activarlo en Ajustes.
  Los iconos promovidos usan imágenes en caché de Windows y pueden no reflejar
  animaciones o estados de voz/silencio en vivo; el panel de iconos ocultos es nativo.
  Con varias pantallas, la barra aparece en cada una.
- Una isla curva en la barra superior con los límites de Claude Code, Codex,
  OpenCode Go, Z.ai GLM Coding Plan, Gemini CLI y Antigravity. Z.ai muestra
  sus límites de 5 horas y de la semana; las cuotas de Gemini Pro y Flash
  aparecen por separado cuando están disponibles.
  Claude usa la sesión de Code, con respaldo local de Desktop si se verifican
  la cuenta y la organización y la muestra no supera los 20 minutos.
  No se lee la sesión del navegador ni se descifran credenciales de Desktop.
- App de Ajustes con cambios en vivo y efecto genio configurable. Doce idiomas:
  español, inglés, francés, alemán, chino simplificado, hindi, árabe, bengalí,
  portugués, ruso, coreano y persa.
- Una estantería en la isla: suelta archivos sobre la barra superior para
  guardar una copia y arrástralos después a cualquier aplicación. Hasta 512 MB
  por archivo; se vacía al salir de Muelle.
  Elige uno en el desplegable o sigue automáticamente el idioma de Windows.

El efecto genio está **activado por defecto** y se puede desactivar en Ajustes →
Ventanas. Mientras está activo, Muelle
desactiva las transiciones de Windows en las ventanas que sigue, para poder
dibujar su animación; las devuelve al cerrarse.

## Instalar

**[Descargar Muelle-Setup.exe](https://github.com/crafter-station/Muelle/releases/latest/download/Muelle-Setup.exe)**
(Windows 10 versión 1903 o posterior, o Windows 11; 64 bits) o elige una versión en
[Releases](https://github.com/crafter-station/Muelle/releases).

1. Ejecuta `Muelle-Setup.exe`. Se instala solo para tu usuario: sin permisos de
   administrador, sin asistente, en unos dos segundos.
2. Muelle es nuevo, así que SmartScreen puede no reconocerlo todavía y decir que
   protegió tu PC. Elige **Más información → Ejecutar de todas formas**. Ver la
   [política de firma de código](https://muelle.crafter.run/code-signing-policy).
3. Aparece el dock y se oculta la barra de tareas de Windows. Desde entonces Muelle
   se abre al iniciar Windows; puedes desactivarlo en Ajustes → Sistema.

Abre **Muelle** desde el menú Inicio (o clic derecho en el dock → *Ajustes de
Muelle…*) para cambiar el dock. Ajustes también busca actualizaciones y las instala.

Para salir de Muelle y volver a mostrar la barra de tareas, haz clic derecho en
el dock → *Salir de Muelle*.
Para quitarlo del todo: Configuración de Windows → Aplicaciones → Aplicaciones
instaladas → Muelle → Desinstalar; la barra vuelve y no queda nada en marcha.

## Probarlo desde el código

### Requisitos

- Windows 10 (versión 1903 o posterior) o Windows 11. En Windows 10, Muelle
  usa el desenfoque de fondo del sistema cuando los efectos de transparencia de
  Windows están activados y vuelve a paneles sólidos en caso contrario.
- Rust con la toolchain MSVC y las Build Tools de C++ de Visual Studio
- Node.js y pnpm

### Ejecutar el dock

Desde la raíz del repositorio:

```powershell
cargo run -p muelle
```

El dock oculta la barra de tareas mientras está en marcha. Pulsa **Ctrl+C** en la
terminal para salir; Muelle debería devolver la barra solo. Para devolverla a mano:

```powershell
cargo run -p muelle -- --restore
```

### Ejecutar Ajustes

Con el dock en marcha, abre otra terminal y ejecuta:

```powershell
cd apps\settings
pnpm install
pnpm tauri dev
```

Se abre la ventana de Ajustes. Los cambios de la interfaz se recargan solos; tras
cambiar el backend en Rust, reinicia `tauri dev`. Los cambios de Ajustes se
aplican al dock en marcha.

## Compilar y probar

Consulta [CONTRIBUTING.md](CONTRIBUTING.md) para los requisitos de contribución
y las pruebas que deben acompañar una PR.

Desde la raíz del repositorio:

```powershell
cargo fmt --all -- --check
cargo test --workspace --locked
```

Para compilar la interfaz de Ajustes:

```powershell
cd apps\settings
pnpm build
```

## Estructura

| Ruta | Para qué |
|---|---|
| `apps/dock` | El dock nativo de Windows |
| `apps/settings` | La app de Ajustes (Tauri) |
| `crates/muelle-core` | Lógica de disposición y animación, independiente de la plataforma |
| `crates/muelle-shell` | Integración con el shell de Windows |
| `crates/muelle-config` | Ajustes compartidos y su guardado |
| `muelle/` | La web (Astro) |

## Privacidad

Muelle no recoge datos, no tiene telemetría y nunca envía nada al proyecto. Hace
dos tipos de conexión de red, ambas opcionales:

- **Actualizaciones:** Ajustes pregunta a GitHub Releases si hay una versión
  nueva al abrirse y, una vez al día, un par de minutos después de encender el
  ordenador, Muelle hace lo mismo en segundo plano e instala lo que encuentre
  (el dock en sí nunca usa la red). La instalación se desactiva en Ajustes →
  Sistema → *Instalar actualizaciones automáticamente*, y todo con *Buscar
  actualizaciones automáticamente*.
- **Uso de proveedores de IA:** mientras un cliente compatible está abierto,
  Muelle reutiliza su sesión local para consultar los límites disponibles de
  su proveedor cada cinco minutos mientras está visible, o al pulsar Actualizar.
  Gemini CLI y Antigravity pueden mostrar por separado las cuotas de Gemini Pro
  y Flash; Antigravity se consulta mediante su servicio local. Las credenciales
  permanecen en memoria; Muelle no las guarda. Para Z.ai Coding Plan, Muelle
  lee la clave del `auth.json` local de OpenCode o de `ZAI_API_KEY` /
  `ZHIPU_API_KEY` y la envía al servicio de cuotas de Z.ai. Desactiva las
  consultas en Ajustes → Barra superior → *Mostrar uso de proveedores de IA*.
- **Notificaciones:** el contenido y los avisos de las notificaciones se procesan exclusivamente en la memoria local de tu equipo; nunca se escriben en disco, ni se guardan en registros ni se transmiten por la red.

Detalles: [muelle.crafter.run/privacy](https://muelle.crafter.run/privacy).
