use leptos::prelude::*;

use super::{client::Client, dialog::DialogPanel};

#[component]
pub(super) fn Rules(client: Client) -> impl IntoView {
    view! {
        <DialogPanel client title={("How to play", "Как играть")}>
            <div class="game-rules">
                <section>
                    <h3>{client.text("Room and roles", "Комната и роли")}</h3>
                    <p>{client.text("The host creates a room and shares its code. Join with your name and the code. At least two players are needed. The host can play or observe. In each round, one player explains, one guesses, and the others watch. Only the explainer and the host when observing can see the word.", "Ведущий создаёт комнату и делится кодом. Для входа укажите имя и код. Нужны минимум два игрока. Ведущий может играть или наблюдать. В каждом раунде один игрок объясняет, другой отгадывает, остальные наблюдают. Слово видят только объясняющий и ведущий, если он наблюдает.")}</p>
                </section>
                <section>
                    <h3>{client.text("Play a round", "Как проходит раунд")}</h3>
                    <ol>
                        <li>{client.text("The explainer selects Ready. The first word appears after a three-second countdown.", "Объясняющий нажимает «Готов». Первое слово появляется после трёхсекундного отсчёта.")}</li>
                        <li>{client.text("Describe the word in English. The guesser says their answers aloud in the class voice call.", "Объясняйте слово по-английски. Отгадывающий произносит ответы вслух в голосовом созвоне.")}</li>
                        <li>{client.text("Select Guessed for a correct answer. The next card appears and the timer keeps running. You can’t skip a card.", "За верный ответ нажмите «Отгадано». Появится следующая карточка, таймер продолжит идти. Пропустить карточку нельзя.")}</li>
                        <li>{client.text("Failed ends the round immediately and keeps earlier correct answers. If time runs out, the guesser can make one final guess, which can be recorded during review.", "Кнопка «Провал» сразу завершает раунд, прежние верные ответы сохраняются. Если время вышло, отгадывающий может дать одну последнюю догадку, которую можно учесть при проверке.")}</li>
                    </ol>
                </section>
                <section>
                    <h3>{client.text("Clues and modes", "Подсказки и режимы")}</h3>
                    <p>{client.text("Avoid the answer, its forms and related words, translations, spelling, letters, syllables, rhymes, similar sounds, and gestures.", "Нельзя произносить ответ, его формы и однокоренные слова, подсказывать перевод, написание, буквы, слоги, рифмы или созвучия, а также показывать жестами.")}</p>
                    <dl>
                        <dt>"Classic"</dt><dd>{client.text("Describe the word in English using the general rules.", "Объясняйте по-английски по общим правилам.")}</dd>
                        <dt>"Taboo"</dt><dd>{client.text("Avoid the additional forbidden words shown on the card.", "Избегайте дополнительных запрещённых слов на карточке.")}</dd>
                        <dt>"One Word"</dt><dd>{client.text("Give exactly one English clue word per card.", "Дайте ровно одну английскую ассоциацию на карточку.")}</dd>
                        <dt>"Idioms"</dt><dd>{client.text("Explain the meaning of the idiom.", "Объясняйте смысл идиомы.")}</dd>
                        <dt>"Phrasal Verbs"</dt><dd>{client.text("Explain the meaning of the phrasal verb without saying it.", "Объясняйте значение фразового глагола, не произнося его.")}</dd>
                    </dl>
                </section>
                <section>
                    <h3>{client.text("Scores and turns", "Очки и смена пар")}</h3>
                    <p>{client.text("Each correct answer earns one point for both players. A missed word carries no penalty. The explainer or host confirms the round results. Each active player explains and guesses once per circle. After the game everyone can see the final scores and played words.", "За верный ответ оба игрока получают по одному очку. За неотгаданное слово штрафа нет. Объясняющий или ведущий подтверждает результаты раунда. За круг каждый активный игрок один раз объясняет и один раз отгадывает. После игры всем доступны итоговые очки и список сыгранных слов.")}</p>
                </section>
                <section>
                    <h3>{client.text("The hat and breaks", "Шляпа и перерывы")}</h3>
                    <p>{client.text("All pairs draw from the same hat. Guessed cards leave the hat. The host can choose whether missed cards return for later rounds. Settings changes apply at the next circle. The host can pause and resume a round. If a player in the current pair disconnects, the game pauses automatically.", "У всех пар одна шляпа. Отгаданные карточки выходят из игры. Ведущий выбирает, возвращать ли неотгаданные карточки для следующих раундов. Новые настройки вступают в силу со следующего круга. Ведущий может поставить раунд на паузу и продолжить его. При обрыве связи у игрока текущей пары раунд ставится на паузу автоматически.")}</p>
                </section>
            </div>
        </DialogPanel>
    }
}
