// People write here to the author of a world without the program. The server is the same, and so are the reports.

const PICTURES = 12;
const LONGEST_SIDE = 3840;
const LONGEST_TEXT = 10_000;
/** The version of the text above the checkbox. The server knows it too. */
const AGREEMENT = 3;

const { worlds, open } = JSON.parse(find("start").textContent);
const page = document.documentElement;
const form = find("form");
const text = find("text");
const world = find("world");
const agree = find("agree");

function find(id) {
	return document.getElementById(id);
}

function make(tag, properties, ...children) {
	const element = Object.assign(document.createElement(tag), properties);
	element.append(...children);
	return element;
}

/** A text in both languages. The style shows only the one that the page speaks now. */
function tr(uk, en) {
	const both = document.createDocumentFragment();
	both.append(make("span", { className: "uk" }, uk), make("span", { className: "en" }, en));
	return both;
}

/** A browser may forbid the storage. Then everything is remembered only until the page is closed. */
const memory = {};

function recall(name) {
	try {
		return JSON.parse(localStorage.getItem(name));
	} catch {
		return memory[name] ?? null;
	}
}

function remember(name, value) {
	memory[name] = value;
	try {
		localStorage.setItem(name, JSON.stringify(value));
	} catch (error) {
		console.warn(error);
	}
}

// Languages

function speak(language) {
	page.lang = language;
	document.title = document.querySelector("title").dataset[language];
	for (const button of document.querySelectorAll(".languages button")) {
		button.ariaPressed = String(button.value === language);
	}
	// An option can hold only one text.
	const [first] = world.options;
	if (first?.value === "") first.textContent = language === "uk" ? "Виберіть світ" : "Choose the world";
}

for (const button of document.querySelectorAll(".languages button")) {
	button.addEventListener("click", () => {
		remember("language", button.value);
		speak(button.value);
	});
}

// Talking to the server

class Refusal extends Error {}

async function ask(method, path, body) {
	const key = recall("key");
	const answer = await fetch(path, {
		method,
		headers: key === null ? {} : { Authorization: `Bearer ${key}` },
		body: body === undefined || body instanceof Blob ? body : JSON.stringify(body),
	}).catch((error) => {
		console.warn(error);
		throw new Refusal("offline");
	});
	if (answer.ok) return answer;
	const { error } = await answer.json().catch(() => ({}));
	throw new Refusal(error);
}

function explain(error) {
	console.warn(error);
	switch (error.message) {
		case "offline":
			return tr(
				"Немає зв'язку із сервером. Перевірте інтернет і спробуйте ще раз.",
				"The server cannot be reached. Check your internet connection and try again.",
			);
		case "closed":
			return tr(
				"Автор світу поки не приймає повідомлень від усіх охочих.",
				"The author of the world does not take messages from everybody yet.",
			);
		case "crowd":
			return tr(
				"Зараз пише забагато нових людей. Спробуйте за кілька хвилин, а якщо не вийде, то завтра.",
				"Too many new people are writing now. Try again in a few minutes, or tomorrow if that does not help.",
			);
		case "too_many":
			return tr(
				"Сьогодні з цього браузера надіслано вже забагато. Спробуйте завтра.",
				"Too much has been sent from this browser today. Try again tomorrow.",
			);
		case "full":
			return tr(
				"Текст автор отримає, але для зображень на сервері не вистачило місця. Надішліть їх пізніше.",
				"The author will get the text, but the server has no space left for the pictures. Send them later.",
			);
		case "too_large":
			return tr("Повідомлення завелике.", "The message is too large.");
		case "broken_file":
			return tr("Зображення пошкодилося дорогою. Спробуйте ще раз.", "A picture was damaged on the way. Try again.");
		case "world_does_not_collect":
			return tr(
				"Автор цього світу більше не приймає повідомлень.",
				"The author of this world no longer takes messages.",
			);
		default:
			return tr(
				"На сервері сталася помилка. Спробуйте ще раз трохи пізніше.",
				"Something went wrong on the server. Try again a little later.",
			);
	}
}

// Pictures

let pictures = [];
/** Pictures are redrawn one after another, because a phone has little memory. */
let redrawing = Promise.resolve();

/**
 * Draws a picture anew. Whatever else the file holds stays behind: the place where a photo was taken, or the names of
 * players that VRChat writes into it.
 */
async function redraw(file) {
	const image = new Image();
	image.src = URL.createObjectURL(file);
	try {
		await image.decode();
		const scale = Math.min(1, LONGEST_SIDE / Math.max(image.naturalWidth, image.naturalHeight));
		const width = Math.max(1, Math.round(image.naturalWidth * scale));
		const height = Math.max(1, Math.round(image.naturalHeight * scale));
		const canvas = make("canvas", { width, height });
		const context = canvas.getContext("2d");
		context.fillStyle = "#fff";
		context.fillRect(0, 0, width, height);
		context.imageSmoothingQuality = "high";
		context.drawImage(image, 0, 0, width, height);
		const encode = (type) => new Promise((done) => canvas.toBlob(done, type, 0.9));
		let blob = await encode("image/jpeg");
		// Drawings and windows with text are often smaller as PNG, and sharper too.
		if (file.type === "image/png") {
			const png = await encode("image/png");
			if (png.size < blob.size * 0.8) blob = png;
		}
		return { width, height, blob, sha256: await sha256(blob), url: URL.createObjectURL(blob) };
	} finally {
		URL.revokeObjectURL(image.src);
	}
}

async function sha256(blob) {
	const bytes = await crypto.subtle.digest("SHA-256", await blob.arrayBuffer());
	return hex(new Uint8Array(bytes));
}

function hex(bytes) {
	return [...bytes].map((byte) => byte.toString(16).padStart(2, "0")).join("");
}

function add(files) {
	if (!open || sending || files.length === 0) return;
	forgetAttempt();
	const note = find("picture-note");
	note.replaceChildren();
	const complain = (uk, en) => note.append(make("p", {}, tr(uk, en)));
	const free = PICTURES - pictures.length;
	if (files.length > free) {
		complain(
			`Можна додати щонайбільше ${PICTURES} зображень. Решту пропущено.`,
			`You can add up to ${PICTURES} pictures. The rest were skipped.`,
		);
	}
	for (const file of [...files].slice(0, free)) {
		const picture = { url: null };
		pictures.push(picture);
		redrawing = redrawing.then(async () => {
			if (!pictures.includes(picture)) return;
			try {
				Object.assign(picture, await redraw(file));
			} catch (error) {
				console.warn(error);
				pictures = pictures.filter((other) => other !== picture);
				complain(
					`Браузер не зміг відкрити «${file.name}» як зображення. Збережіть його у форматі JPEG або PNG і додайте ще раз.`,
					`The browser could not open “${file.name}” as a picture. Save it as JPEG or PNG and add it again.`,
				);
			}
			showPictures();
		});
	}
	showPictures();
}

function showPictures() {
	const cross = '<svg viewBox="0 0 14 14" aria-hidden="true"><path d="M2 2l10 10M12 2L2 12"/></svg>';
	find("pictures").replaceChildren(
		...pictures.map((picture, i) => {
			const name = tr(`Прибрати зображення ${i + 1}`, `Remove picture ${i + 1}`);
			const label = make("span", { className: "hidden-text" }, name);
			const remove = make("button", { type: "button", className: "remove" }, label);
			remove.insertAdjacentHTML("beforeend", cross);
			remove.addEventListener("click", () => {
				pictures.splice(i, 1);
				if (picture.url !== null) URL.revokeObjectURL(picture.url);
				showPictures();
				(find("pictures").querySelectorAll(".remove")[i] ?? find("choose")).focus();
			});
			return make("li", {}, thumbnail(picture.url, i + 1), remove);
		}),
	);
}

/** A small picture that opens in full size. Without an address it says that the picture is on its way. */
function thumbnail(url, number) {
	const button = make("button", { type: "button", className: "picture", disabled: true }, tr("Хвилинку…", "One moment…"));
	button.show = (address) => {
		const label = tr(`Переглянути зображення ${number}`, `Look at picture ${number}`);
		button.replaceChildren(make("img", { src: address, alt: "" }), make("span", { className: "hidden-text" }, label));
		button.disabled = false;
		button.onclick = () => {
			viewer.querySelector("img").src = address;
			viewer.showModal();
		};
	};
	if (url !== null) button.show(url);
	return button;
}

const viewer = find("viewer");
viewer.addEventListener("click", () => viewer.close());

find("choose").addEventListener("click", () => find("files").click());
find("files").addEventListener("change", (event) => {
	add(event.target.files);
	// Otherwise the same file could not be chosen again.
	event.target.value = "";
});

// A picture that falls past the frame must not open instead of the page.
const holdsFiles = (event) => event.dataTransfer?.types.includes("Files");
document.addEventListener("dragover", (event) => {
	if (!holdsFiles(event)) return;
	event.preventDefault();
	document.body.classList.add("dragging");
});
document.addEventListener("dragleave", (event) => {
	if (event.relatedTarget === null) document.body.classList.remove("dragging");
});
document.addEventListener("drop", (event) => {
	if (!holdsFiles(event)) return;
	event.preventDefault();
	document.body.classList.remove("dragging");
	add(event.dataTransfer.files);
});
document.addEventListener("paste", (event) => {
	// Office programs put a picture next to the text that was copied.
	if (event.clipboardData.files.length === 0 || event.clipboardData.types.includes("text/plain")) return;
	event.preventDefault();
	add(event.clipboardData.files);
});

// Sending

/** Kept until everything has arrived, so that a second attempt continues the same report. */
let draft = recall("draft") ?? { comment: "" };
let sending = false;

function say(place, kind, ...paragraphs) {
	place.className = kind;
	place.replaceChildren(...paragraphs.map((paragraph) => make("p", {}, paragraph)));
}

function now() {
	const time = new Date();
	const offset = -time.getTimezoneOffset();
	const two = (n) => String(Math.trunc(Math.abs(n))).padStart(2, "0");
	const local = new Date(time.getTime() + offset * 60_000).toISOString().slice(0, -1);
	return `${local}${offset < 0 ? "-" : "+"}${two(offset / 60)}:${two(offset % 60)}`;
}

async function introduce() {
	const answer = await ask("POST", "/api/keys", { agreed: AGREEMENT }).catch((error) => {
		throw error.message === "too_many" ? new Refusal("crowd") : error;
	});
	remember("key", (await answer.json()).key);
	// What was begun with another key can be continued only with that one.
	delete draft.id;
}

async function deliver() {
	const state = find("state");
	if (recall("key") === null) await introduce();
	if (draft.id === undefined) {
		draft.number ??= (recall("number") ?? 0) + 1;
		Object.assign(draft, { id: hex(crypto.getRandomValues(new Uint8Array(16))), taken_at: now() });
		remember("number", draft.number);
		remember("draft", draft);
	}
	const named = pictures.map((picture, i) => {
		const type = picture.blob.type === "image/png" ? "png" : "jpg";
		return { ...picture, file: `ref-${i + 1}.${type}` };
	});
	const { id, name } = worlds.find((one) => one.id === world.value);
	const report = {
		format: 1,
		id: draft.id,
		number: draft.number,
		taken_at: draft.taken_at,
		source: "web",
		status: "open",
		comment: draft.comment.trim(),
		world: { id, name, version: null },
		pose: null,
		no_pose: null,
		shot: null,
		marks: [],
		references: named.map(({ file, width, height }) => ({ file, width, height })),
	};
	const files = Object.fromEntries(named.map((picture) => [picture.file, picture.sha256]));
	const { missing } = await (await ask("PUT", `/api/reports/${draft.id}`, { report, files })).json();
	for (const [i, file] of missing.entries()) {
		const [n, all] = [i + 1, missing.length];
		say(state, "", tr(`Надсилаю зображення ${n} з ${all}…`, `Sending picture ${n} of ${all}…`));
		await ask("PUT", `/api/reports/${draft.id}/${file}`, named.find((picture) => picture.file === file).blob);
	}
	for (const { file, url } of named) arrived.set(`${draft.id}/${file}`, url);
}

/** What is still missing in the form, together with the field where it is missing. */
function lacking() {
	const length = text.value.trim().length;
	if (world.value === "") return [world, tr("Виберіть світ, про який пишете.", "Choose the world you are writing about.")];
	if (length === 0) return [text, tr("Напишіть, що не так або чого бракує.", "Write what is wrong or what is missing.")];
	if (length > LONGEST_TEXT) {
		return [
			text,
			tr(
				`Текст задовгий. Вміщується ${LONGEST_TEXT} знаків, а в ньому ${length}.`,
				`The text is too long. It may have ${LONGEST_TEXT} characters, and it has ${length}.`,
			),
		];
	}
	if (!agree.checked) {
		return [agree, tr("Щоб надіслати повідомлення, поставте цю позначку.", "To send the message, tick this box.")];
	}
	return null;
}

/** Stands under the field in which something is missing. */
const complaint = make("p", { className: "problem complaint", role: "alert" });

/** What was said about the last attempt does not concern the next one. */
function forgetAttempt() {
	find("state").replaceChildren();
	complaint.remove();
	for (const field of [world, text, agree]) field.ariaInvalid = "false";
}

form.addEventListener("input", forgetAttempt);

form.addEventListener("submit", async (event) => {
	event.preventDefault();
	if (sending) return;
	forgetAttempt();
	const lack = lacking();
	if (lack !== null) {
		const [field, words] = lack;
		field.ariaInvalid = "true";
		complaint.replaceChildren(words);
		field.closest(".field").append(complaint);
		field.focus();
		return;
	}
	const state = find("state");
	sending = true;
	find("fields").disabled = true;
	say(state, "", tr("Надсилаю…", "Sending…"));
	state.scrollIntoView({ block: "nearest" });
	try {
		await redrawing;
		await deliver().catch((error) => {
			if (error.message !== "unknown_key") throw error;
			remember("key", null);
			return deliver();
		});
		draft = { comment: "" };
		remember("draft", draft);
		text.value = "";
		pictures = [];
		showPictures();
		find("picture-note").replaceChildren();
		say(
			state,
			"success",
			tr("Повідомлення надіслано. Дякуємо!", "Your message has been sent. Thank you!"),
			tr(
				"Відповідь з'явиться нижче. Щоб її побачити, відкрийте потім цю сторінку в цьому самому браузері.",
				"The answer will appear below. To see it, open this page later in the same browser.",
			),
		);
		showMessages();
	} catch (error) {
		const kept = tr("Усе, що ви додали, лишилося на сторінці.", "Everything you have added is still on the page.");
		say(state, "problem", explain(error), kept);
	}
	sending = false;
	find("fields").disabled = false;
	find("send").focus({ preventScroll: true });
	state.scrollIntoView({ block: "nearest" });
});

addEventListener("beforeunload", (event) => {
	if (sending) event.preventDefault();
});

text.addEventListener("input", () => {
	draft.comment = text.value;
	remember("draft", draft);
});

// What was sent from this browser

/** Addresses of pictures that are here already, by the report and the file. */
const arrived = new Map();
const watcher = new IntersectionObserver(
	(entries) => {
		for (const { target, isIntersecting } of entries) {
			if (!isIntersecting) continue;
			watcher.unobserve(target);
			target.fetch();
		}
	},
	{ rootMargin: "200px" },
);

async function showMessages() {
	if (recall("key") === null) return;
	const state = find("mine-state");
	const found = [];
	try {
		for (let after = 0, more = true; more; ) {
			const part = await (await ask("GET", `/api/reports?mine&after=${after}`)).json();
			found.push(...part.reports);
			({ revision: after, more } = part);
		}
		state.replaceChildren();
	} catch (error) {
		if (error.message === "unknown_key") return remember("key", null);
		find("mine").hidden = false;
		return say(
			state,
			"problem",
			explain(error),
			tr("Щоб побачити свої повідомлення, оновіть сторінку.", "To see your messages, reload the page."),
		);
	}
	found.sort((a, b) => Date.parse(b.report.taken_at) - Date.parse(a.report.taken_at));
	find("messages").replaceChildren(...found.map(message));
	find("mine").hidden = found.length === 0;
	showNews(found.map(({ answer }) => answer?.at ?? 0));
}

/** The list stands below the form, so the top of the page says that there is something new in it. */
function showNews(times) {
	const fresh = times.filter((at) => at > (recall("seen") ?? 0)).length;
	find("news").hidden = fresh === 0;
	find("news").firstChild.replaceChildren(
		fresh === 1
			? tr("Автор світу відповів на ваше повідомлення", "The author of the world has answered your message")
			: tr(`Нові відповіді автора світу: ${fresh}`, `New answers of the author of the world: ${fresh}`),
	);
	if (fresh === 0) return;
	const reader = new IntersectionObserver((entries) => {
		if (!entries.some((entry) => entry.isIntersecting)) return;
		reader.disconnect();
		remember("seen", Math.max(...times));
	});
	for (const answer of document.querySelectorAll(".answer")) reader.observe(answer);
}

function statusOf(status) {
	if (status === "fixed") return make("span", { className: "success" }, tr("Виправлено", "Fixed"));
	if (status === "declined") return make("span", {}, tr("Відхилено", "Declined"));
	return make("span", {}, tr("Ще не виправлено", "Not fixed yet"));
}

function message({ report, files, status, answer, issue }) {
	const time = new Date(report.taken_at);
	const date = (language) => new Intl.DateTimeFormat(language, { dateStyle: "long", timeStyle: "short" }).format(time);
	const when = make("time", { dateTime: report.taken_at }, tr(date("uk"), date("en-GB")));
	const about = make("div", { className: "about" }, when);
	if (worlds.length > 1) about.append(make("span", {}, report.world.name));
	about.append(statusOf(status));
	const item = make("li", {}, about, make("p", { className: "words" }, report.comment));

	const here = report.references.filter(({ file }) => files.includes(file));
	if (here.length > 0) {
		const shown = here.map(({ file }, i) => make("li", {}, sentPicture(`${report.id}/${file}`, i + 1)));
		item.append(make("ul", { className: "pictures" }, ...shown));
	}
	if (here.length < report.references.length) {
		const [n, all] = [here.length, report.references.length];
		const words = tr(`Дійшло зображень: ${n} з ${all}.`, `Pictures that arrived: ${n} of ${all}.`);
		item.append(make("p", { className: "hint" }, words));
	}
	if (answer !== null) {
		const title = make("p", { className: "label" }, tr("Відповідь", "Answer"));
		item.append(make("div", { className: "answer" }, title, make("p", { className: "words" }, ...linked(answer.text))));
	}
	if (issue !== null) {
		const words = tr("Відкрити issue на GitHub", "Open the issue on GitHub");
		item.append(make("p", { className: "issue" }, make("a", { href: issue, target: "_blank", rel: "noopener noreferrer" }, words)));
	}
	item.append(deletion(report.id, item));
	return item;
}

/** The author may point to a page, for example to an issue on GitHub. */
function linked(words) {
	return words.split(/(https:\/\/[^\s<>"«»]*[^\s<>"«».,;:!?)])/).map((part, i) => {
		return i % 2 === 0 ? part : make("a", { href: part, target: "_blank", rel: "noopener noreferrer" }, part);
	});
}

function sentPicture(path, number) {
	const button = thumbnail(arrived.get(path) ?? null, number);
	button.fetch = async () => {
		try {
			const url = URL.createObjectURL(await (await ask("GET", `/api/reports/${path}`)).blob());
			arrived.set(path, url);
			button.show(url);
		} catch (error) {
			console.warn(error);
			button.replaceChildren(tr("Не відкрилося", "Did not open"));
		}
	};
	if (!arrived.has(path)) watcher.observe(button);
	return button;
}

function deletion(id, item) {
	const actions = make("div", { className: "actions" });
	const button = (label, action, className = "") => {
		const made = make("button", { type: "button", className }, label);
		made.addEventListener("click", action);
		return made;
	};
	const offer = () => actions.replaceChildren(button(tr("Видалити", "Delete"), confirm));
	const confirm = () => {
		const question = tr(
			"Видалити це повідомлення? Автор світу його більше не побачить.",
			"Delete this message? The author of the world will no longer see it.",
		);
		const no = button(tr("Не видаляти", "Keep it"), () => {
			offer();
			actions.firstChild.focus();
		});
		actions.replaceChildren(make("p", {}, question), button(tr("Видалити", "Delete"), remove, "danger"), no);
		no.focus();
	};
	const remove = async () => {
		for (const one of actions.querySelectorAll("button")) one.disabled = true;
		const state = find("mine-state");
		try {
			await ask("DELETE", `/api/reports/${id}`);
			item.remove();
			say(state, "success", tr("Повідомлення видалено.", "The message has been deleted."));
			find("mine-title").focus();
		} catch (error) {
			offer();
			actions.prepend(make("p", { className: "problem", role: "alert" }, explain(error)));
			actions.querySelector("button").focus();
		}
	};
	offer();
	return actions;
}

// Start

const wanted = new URLSearchParams(location.search).get("world");
if (worlds.length > 1) world.append(make("option", { value: "" }));
world.append(...worlds.map(({ id, name }) => make("option", { value: id }, name)));
if (worlds.some(({ id }) => id === wanted)) world.value = wanted;
world.hidden = worlds.length === 1;
find("only-world").textContent = worlds.length === 1 ? worlds[0].name : "";
speak(recall("language") ?? page.lang);
text.value = draft.comment;
agree.checked = recall("key") !== null;
form.hidden = !open;
find("lead").hidden = !open;
find("closed").hidden = open;
showMessages();
