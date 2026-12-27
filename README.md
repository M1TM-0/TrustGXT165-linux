# Trust GXT 165 para Linux

Versão nativa, em Rust, do programa de configuração do mouse Trust GXT 165 / Celox (USB 145f:0276).
Botões, macros, DPI, iluminação e polling rate, sem Wine.

![Janela principal](docs/main.png)
![Uma cor para cada LED](docs/zones.png)
![Editor de macros](docs/macros.png)

Projeto independente, sem vínculo com a Trust. Feito e testado no CachyOS com Hyprland. Use por sua conta e risco.

## Instalar

Precisa de Rust, systemd, `notify-send` (libnotify) e `gtk-launch` (gtk3).

    git clone https://github.com/M1TM-0/trust-gxt165-linux
    cd trust-gxt165-linux
    ./install.sh

Compila, instala em `~/.local/bin` e pede a senha só para a regra udev, que libera o acesso ao mouse.
Se ainda aparecer "No permission", desconecte e reconecte o mouse.

## Usar

- Nada é enviado ao mouse até clicar em **Apply** (ou confirmar **Restore**).
- Botões, macros, DPI, iluminação e polling rate ficam gravados no próprio mouse.
- **Open program** (menu de cada botão) abre um programa ou roda um comando. O mouse envia uma tecla que teclados comuns
  não têm (F13 a F19 e F24), e o serviço `gxt165.service` a reconhece. Só funciona neste computador.
- **DPI Setting:** o quadrado colorido é a cor do LED daquele nível; **Show on screen** mostra o DPI ao trocar no mouse.
- **Macro Editor > Insert text** monta a macro que digita um texto (até uns 30 caracteres).
- Perfis importados não trazem comandos, por segurança.
- **Mouse Parameter** muda o Hyprland e o GSettings na hora, não o mouse. Um reload do Hyprland desfaz a parte
  do ponteiro; para repor ao iniciar a sessão, coloque `gxt165 --apply-system` no autostart.
- Perfis e macros: `~/.config/gxt165/config.json`.
- `GXT165_DRY_RUN=1 gxt165` mostra os pacotes no terminal em vez de enviar.

- **Lighting > Rainbow / Zones** dá uma cor para cada LED. **Find LEDs** acende um por vez para você marcar onde ele fica
  na imagem; depois dá para pintar clicando no desenho, ou usar degradês e paletas.

## Código

- `src/protocol.rs`: monta os três feature reports HID. Os testes comparam com pacotes gerados pelo
  executável original (`tests/golden.json`).
- `src/device.rs`: envio por hidraw. Lê o mouse antes e não escreve nada se o sensor não for o esperado.
- `src/daemon.rs`: serviço em segundo plano; só lê o mouse. `gxt165 --listen` mostra o que ele envia.
- `src/text.rs`: texto para teclas (ABNT2 e US).
- `src/app.rs`, `src/dialogs.rs`, `src/skin.rs`: interface, com as imagens do programa original.

Testes: `cargo test` (não acessam o mouse).

## Direitos

As imagens e a fonte em `assets/` e o ícone vêm do programa original e pertencem aos seus donos (Trust e os autores da
fonte). A marca Trust é da Trust.

## Remover

    systemctl --user disable --now gxt165.service
    rm ~/.config/systemd/user/gxt165.service
    rm ~/.local/bin/gxt165 ~/.local/share/applications/gxt165.desktop ~/.local/share/icons/hicolor/48x48/apps/gxt165.png
    sudo rm /etc/udev/rules.d/70-gxt165.rules
