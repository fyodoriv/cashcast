/**
 * Practice questions for the Canadian citizenship test.
 *
 * Built from the official study guide, Discover Canada (IRCC, 2012). These are
 * practice questions, not the official ones. Public facts only: no personal data.
 *
 * Each row: [topic, question, answers (the FIRST one is right), why].
 * The view shuffles the answers before it shows them.
 */

export const TOPICS = {
  R: "Rights and responsibilities",
  W: "Who we are",
  H: "History",
  M: "Modern Canada",
  G: "Government",
  E: "Elections",
  J: "Justice",
  S: "Symbols",
  C: "Economy",
  P: "Regions",
  N: "Who holds office now",
} as const;

export type Topic = keyof typeof TOPICS;
export type Question = readonly [topic: Topic, question: string, answers: readonly string[], why: string];

/** The day the "Who holds office now" answers were read on the official sites. */
export const OFFICE_CHECKED = "Sun Nov 29, 2026";

/** The real test: 20 questions, 45 minutes, pass with 15 right. */
export const EXAM = { questions: 20, minutes: 45, pass: 15 } as const;

export const GUIDE_URL =
  "https://www.canada.ca/en/immigration-refugees-citizenship/corporate/publications-manuals/discover-canada/read-online.html";

const TF = ["True", "False"] as const;

/** Facts that change after the 2012 guide: they must name their source and read date. */
export const changes = (q: Question) => q[0] === "N" || /electoral districts/.test(q[1]);

export const QUESTIONS: readonly Question[] = [
  [
    "R",
    "Which of these is a responsibility of Canadian citizenship?",
    ["Serving on a jury when called", "Owning a home", "Joining a political party", "Speaking both official languages"],
    "The guide lists: obey the law, take responsibility for yourself and your family, serve on a jury, vote, help others, protect heritage and environment.",
  ],
  [
    "R",
    "What is the Magna Carta, signed in 1215, also called?",
    [
      "The Great Charter of Freedoms",
      "The British North America Act",
      "The Statute of Westminster",
      "The Royal Proclamation",
    ],
    "The Magna Carta of 1215 is the Great Charter of Freedoms. Canadian rights trace back to it.",
  ],
  [
    "R",
    "What does habeas corpus mean?",
    [
      "The right to challenge unlawful detention by the state",
      "The right to vote in secret",
      "The right to own property",
      "The right to a free lawyer",
    ],
    "Habeas corpus comes from English common law.",
  ],
  [
    "R",
    "In which year was the Canadian Charter of Rights and Freedoms added to the Constitution?",
    ["1982", "1867", "1931", "1965"],
    "The Constitution was amended in 1982 to entrench the Charter.",
  ],
  [
    "R",
    "The Charter begins with words that recognize which two things?",
    ["The supremacy of God and the rule of law", "Peace and order", "Freedom and equality", "The Crown and Parliament"],
    '"Whereas Canada is founded upon principles that recognize the supremacy of God and the rule of law."',
  ],
  [
    "R",
    "What do mobility rights let Canadians do?",
    [
      "Live and work anywhere in Canada, and enter and leave the country freely",
      "Drive in any province without a licence",
      "Travel abroad without a passport",
      "Vote in any province",
    ],
    "Mobility rights also include applying for a passport.",
  ],
  [
    "R",
    "True or false: military service is compulsory in Canada.",
    ["False", "True"],
    "Serving in the Canadian Forces is a noble choice, but it is not compulsory.",
  ],
  [
    "R",
    "Which of these is NOT one of the four fundamental freedoms in the Charter?",
    [
      "Freedom from paying taxes",
      "Freedom of conscience and religion",
      "Freedom of peaceful assembly",
      "Freedom of association",
    ],
    "The four are: conscience and religion; thought, belief, opinion and expression (with the press); peaceful assembly; association.",
  ],
  [
    "R",
    "True or false: in Canada, men and women are equal under the law.",
    TF,
    'The guide says so in plain words. Violence in the home and "honour" crimes are severely punished.',
  ],
  [
    "R",
    "What is the meaning of the rule of law?",
    [
      "No person or group is above the law",
      "Judges make all the laws",
      "The police decide who is guilty",
      "Only citizens must obey the law",
    ],
    "The law applies to everyone, including the government.",
  ],
  [
    "W",
    "Who are the three founding peoples of Canada?",
    [
      "Aboriginal, French and British",
      "Inuit, Métis and Acadian",
      "British, American and French",
      "First Nations, Vikings and British",
    ],
    "The guide uses the word Aboriginal. The test may also say Indigenous.",
  ],
  [
    "W",
    "What are the three groups of Aboriginal peoples?",
    [
      "First Nations, Inuit and Métis",
      "Cree, Haida and Dene",
      "Acadians, Métis and Inuit",
      "Iroquois, Huron and Inuit",
    ],
    "These three groups are named in the Constitution.",
  ],
  [
    "W",
    "What does the word Inuit mean?",
    ['"The people" in the Inuktitut language', '"Northern hunters"', '"Snow dwellers"', '"Friends"'],
    "The Inuit live in small communities across the Arctic.",
  ],
  [
    "W",
    "Who are the Métis?",
    [
      "A distinct people of mixed Aboriginal and European ancestry",
      "French settlers of the Maritimes",
      "Loyalists from the United States",
      "The first peoples of the Arctic",
    ],
    "Most Métis live in the Prairie provinces. Their own dialect is Michif.",
  ],
  [
    "W",
    "What are the two official languages of Canada?",
    ["English and French", "English and Inuktitut", "French and Cree", "English and Spanish"],
    "The federal government must serve people in both languages.",
  ],
  [
    "W",
    "Which is the only officially bilingual province?",
    ["New Brunswick", "Quebec", "Ontario", "Manitoba"],
    "New Brunswick is the only officially bilingual province.",
  ],
  [
    "W",
    "Who are the Acadians?",
    [
      "Descendants of French colonists who settled in the Maritime provinces from 1604",
      "British soldiers who stayed after 1759",
      "Métis people of the Red River",
      "Loyalists who settled in Ontario",
    ],
    'Many were deported between 1755 and 1763, in the "Great Upheaval".',
  ],
  [
    "W",
    "From the 1800s until the 1980s, what did the federal government do with many Aboriginal children?",
    ["Placed them in residential schools", "Sent them to Britain", "Gave them free land", "Enrolled them in the army"],
    "The schools did much harm. Ottawa formally apologized in 2008.",
  ],
  [
    "W",
    "Where do most French-speaking Canadians live?",
    ["Quebec", "New Brunswick", "Ontario", "Manitoba"],
    "About seven million Francophones live in Quebec. One million live in Ontario, New Brunswick and Manitoba.",
  ],
  [
    "H",
    'Where does the name "Canada" come from?',
    [
      'The Iroquoian word "kanata", meaning village',
      "A French word for cold",
      "The name of a Viking king",
      "A British royal title",
    ],
    "Jacques Cartier heard guides use the word in the 1530s.",
  ],
  [
    "H",
    "Who made three voyages across the Atlantic between 1534 and 1542 and claimed the land for France?",
    ["Jacques Cartier", "Samuel de Champlain", "John Cabot", "Henry Hudson"],
    "Cartier was the first European to explore the St. Lawrence River.",
  ],
  [
    "H",
    "Who founded Quebec City in 1608?",
    ["Samuel de Champlain", "Jacques Cartier", "Count Frontenac", "Jean Talon"],
    "Champlain built a fortress at what is now Quebec City.",
  ],
  [
    "H",
    "Which company got exclusive trading rights over the Hudson Bay watershed in 1670?",
    ["The Hudson's Bay Company", "The North West Company", "The Canadian Pacific Railway", "The East India Company"],
    "King Charles II granted the rights.",
  ],
  [
    "H",
    "What happened at the Battle of the Plains of Abraham in 1759?",
    [
      "The British defeated the French at Quebec City",
      "The Americans invaded Montreal",
      "The Métis defeated the army",
      "Canada became a country",
    ],
    "It ended France's empire in America. Both commanders, Wolfe and Montcalm, were killed.",
  ],
  [
    "H",
    "What did the Quebec Act of 1774 do?",
    [
      "It allowed religious freedom for Catholics and restored French civil law",
      "It divided Quebec in two",
      "It ended slavery",
      "It created Canada",
    ],
    "It kept British criminal law.",
  ],
  [
    "H",
    "Who were the United Empire Loyalists?",
    [
      "People loyal to the Crown who fled the American Revolution",
      "French settlers in Acadia",
      "Soldiers of the War of 1812",
      "Fur traders from Scotland",
    ],
    "More than 40,000 settled in Nova Scotia and Quebec.",
  ],
  [
    "H",
    "Where was the first representative assembly elected, in 1758?",
    ["Halifax, Nova Scotia", "Quebec City", "Kingston, Ontario", "St. John's, Newfoundland"],
    "Prince Edward Island followed in 1773 and New Brunswick in 1785.",
  ],
  [
    "H",
    "What did the Constitutional Act of 1791 do?",
    [
      "It divided the Province of Quebec into Upper Canada and Lower Canada",
      "It joined four provinces",
      "It gave women the vote",
      "It ended the fur trade",
    ],
    "Upper Canada is now Ontario. Lower Canada is now Quebec.",
  ],
  [
    "H",
    "In 1793, which province was the first in the Empire to move toward ending slavery?",
    ["Upper Canada", "Lower Canada", "Nova Scotia", "New Brunswick"],
    "Lieutenant Governor John Graves Simcoe led it.",
  ],
  [
    "H",
    "What was the result of the War of 1812?",
    [
      "Canada stayed independent of the United States",
      "Britain lost Quebec",
      "France regained Acadia",
      "The border moved north",
    ],
    "Heroes include Sir Isaac Brock, Chief Tecumseh and Laura Secord.",
  ],
  [
    "H",
    'What does "responsible government" mean?',
    [
      "The ministers must have the support of a majority of elected representatives",
      "The Sovereign makes the laws",
      "Judges choose the Prime Minister",
      "Each province governs alone",
    ],
    "Nova Scotia was the first British North American colony to get it, in 1847-48.",
  ],
  [
    "H",
    "On what date did Confederation happen?",
    ["July 1, 1867", "July 4, 1776", "November 11, 1918", "April 17, 1982"],
    "July 1 is Canada Day.",
  ],
  [
    "H",
    "Which four provinces first formed Confederation?",
    [
      "Ontario, Quebec, Nova Scotia and New Brunswick",
      "Ontario, Quebec, Manitoba and British Columbia",
      "Quebec, Nova Scotia, Prince Edward Island and Newfoundland",
      "Ontario, Manitoba, Alberta and Saskatchewan",
    ],
    "The British North America Act of 1867 joined them.",
  ],
  [
    "H",
    "Who was the first Prime Minister of Canada?",
    ["Sir John A. Macdonald", "Sir Wilfrid Laurier", "Sir George-Étienne Cartier", "William Lyon Mackenzie King"],
    "January 11 is Sir John A. Macdonald Day.",
  ],
  [
    "H",
    "Who was Louis Riel?",
    [
      "A Métis leader, seen as the father of Manitoba",
      "The first Governor General",
      "The builder of the railway",
      "A general in the War of 1812",
    ],
    "He led uprisings in 1869-70 and 1885.",
  ],
  [
    "H",
    "What was completed in 1885 and joined the country from sea to sea?",
    ["The Canadian Pacific Railway", "The Trans-Canada Highway", "The St. Lawrence Seaway", "The Rideau Canal"],
    "European and Chinese workers built much of it. Chinese people later faced the Head Tax.",
  ],
  [
    "H",
    "Which province was the first to give women the right to vote, in 1916?",
    ["Manitoba", "Ontario", "Quebec", "Nova Scotia"],
    "Dr. Emily Stowe founded the suffrage movement in Canada.",
  ],
  [
    "H",
    "What happened at Vimy Ridge in April 1917?",
    [
      "The Canadian Corps captured the ridge",
      "Canada signed a peace treaty",
      "The first Parliament met",
      "The Canadian navy was founded",
    ],
    "April 9 is Vimy Day.",
  ],
  [
    "H",
    "What do Canadians remember on November 11?",
    [
      "The sacrifices of those who served and died in wars",
      "The birth of Confederation",
      "The first Prime Minister",
      "The Charter of Rights",
    ],
    'Remembrance Day. People wear the red poppy. John McCrae wrote "In Flanders Fields" in 1915.',
  ],
  [
    "H",
    "On D-Day, June 6, 1944, which beach did Canadians capture?",
    ["Juno Beach", "Omaha Beach", "Gold Beach", "Dieppe"],
    "About one in ten of the Allied soldiers that day was Canadian.",
  ],
  [
    "H",
    "When did most Canadian women over 21 get the right to vote in federal elections?",
    ["1918", "1867", "1940", "1960"],
    "Quebec gave women the provincial vote in 1940.",
  ],
  [
    "M",
    "Which act of 1969 guarantees French and English services in the federal government?",
    ["The Official Languages Act", "The Quebec Act", "The Constitution Act", "The Canada Health Act"],
    "It followed the Quiet Revolution in Quebec in the 1960s.",
  ],
  [
    "M",
    "In which year did Canada adopt its red and white maple leaf flag?",
    ["1965", "1867", "1931", "1982"],
    "The red-white-red pattern comes from the Royal Military College flag.",
  ],
  [
    "M",
    "Which new territory was created in 1999?",
    ["Nunavut", "Yukon", "Northwest Territories", "Labrador"],
    "Its capital is Iqaluit.",
  ],
  [
    "M",
    "Who discovered insulin?",
    ["Sir Frederick Banting and Charles Best", "Alexander Graham Bell", "Dr. Wilder Penfield", "Sir Sandford Fleming"],
    "Insulin has saved millions of lives of people with diabetes.",
  ],
  [
    "M",
    'Who ran the "Marathon of Hope" in 1980 to raise money for cancer research?',
    ["Terry Fox", "Rick Hansen", "Wayne Gretzky", "Donovan Bailey"],
    "Rick Hansen circled the globe in a wheelchair in 1985.",
  ],
  [
    "M",
    "When did Aboriginal people get the right to vote in federal elections?",
    ["1960", "1867", "1918", "1982"],
    "The vote was extended in 1960.",
  ],
  [
    "M",
    "Who invented basketball in 1891?",
    ["James Naismith", "Lord Stanley", "Terry Fox", "Reginald Fessenden"],
    "James Naismith was Canadian.",
  ],
  [
    "M",
    "In which years did Quebec vote against sovereignty in a referendum?",
    ["1980 and 1995", "1967 and 1982", "1970 and 1990", "1960 and 1976"],
    "Both referendums were defeated.",
  ],
  [
    "G",
    "What are the three key facts about Canada's system of government?",
    [
      "A federal state, a parliamentary democracy and a constitutional monarchy",
      "A republic, a federation and a democracy",
      "A monarchy, a union and a commonwealth",
      "A parliamentary republic with a president",
    ],
    "These three are in the guide word for word.",
  ],
  [
    "G",
    "What are the three parts of Parliament?",
    [
      "The Sovereign, the Senate and the House of Commons",
      "The Prime Minister, the Cabinet and the courts",
      "The Governor General, the premiers and the mayors",
      "The House of Commons, the Supreme Court and the Senate",
    ],
    "A bill must pass both chambers and get royal assent.",
  ],
  [
    "G",
    "Who is Canada's Head of State?",
    ["The Sovereign", "The Prime Minister", "The Governor General", "The Chief Justice"],
    "The Prime Minister is the head of government.",
  ],
  [
    "G",
    "Who represents the Sovereign in Canada?",
    ["The Governor General", "The Prime Minister", "The Speaker", "The Chief Justice"],
    "The Sovereign appoints the Governor General on the Prime Minister's advice, usually for five years.",
  ],
  [
    "G",
    "Who represents the Sovereign in each province?",
    ["The Lieutenant Governor", "The Premier", "The Commissioner", "The Mayor"],
    "In the territories, the Commissioner represents the federal government.",
  ],
  [
    "G",
    "How do senators get their seats?",
    [
      "The Governor General appoints them on the advice of the Prime Minister",
      "Voters elect them every four years",
      "The premiers choose them",
      "The Supreme Court names them",
    ],
    "Senators serve until age 75.",
  ],
  [
    "G",
    "What is the last step before a bill becomes law?",
    ["Royal assent", "A vote in the Senate", "A cabinet meeting", "A court review"],
    "The Governor General grants it on behalf of the Sovereign.",
  ],
  [
    "G",
    "What are the three branches of government?",
    [
      "Executive, legislative and judicial",
      "Federal, provincial and municipal",
      "Crown, Senate and Commons",
      "Police, courts and prisons",
    ],
    "They work together but also check each other.",
  ],
  [
    "G",
    "Which of these is a federal responsibility?",
    ["National defence", "Education", "Health care delivery", "Snow removal"],
    "Federal: defence, foreign policy, citizenship, currency, criminal law, trade between provinces.",
  ],
  [
    "G",
    "Which of these is a provincial responsibility?",
    ["Education", "Foreign policy", "Currency", "Citizenship"],
    "Provinces also run health care, natural resources, highways and civil rights.",
  ],
  [
    "G",
    "Which two areas do the federal and provincial governments share?",
    ["Agriculture and immigration", "Defence and currency", "Education and policing", "Citizenship and criminal law"],
    "The guide names these two as shared.",
  ],
  [
    "G",
    "Who chooses the Cabinet ministers?",
    ["The Prime Minister", "The Governor General alone", "The voters", "The Senate"],
    "Ministers run the federal departments.",
  ],
  [
    "G",
    "What do you call a member of the House of Commons?",
    ["A Member of Parliament (MP)", "A senator", "A Member of Provincial Parliament", "A councillor"],
    "Each MP represents one electoral district, also called a riding.",
  ],
  [
    "G",
    "Which phrase from the British North America Act of 1867 describes Canadian government?",
    [
      "Peace, Order and Good Government",
      "Life, Liberty and Happiness",
      "Liberty, Equality, Fraternity",
      "Unity, Strength and Freedom",
    ],
    "The phrase is from the 1867 act, now the Constitution Act, 1867.",
  ],
  [
    "E",
    "Under the law, when is a federal election held?",
    [
      "On the third Monday in October, every four years after the last general election",
      "Every year on July 1",
      "Every five years in May",
      "When the Senate decides",
    ],
    "The Prime Minister may ask the Governor General to call one earlier.",
  ],
  [
    "E",
    "Who may vote in a federal election?",
    [
      "A Canadian citizen, 18 or older, on the voters' list",
      "Any resident over 16",
      "Only people who own property",
      "Permanent residents and citizens",
    ],
    "You must be a citizen to vote.",
  ],
  [
    "E",
    "True or false: someone can make you say how you voted.",
    ["False", "True"],
    "The ballot is secret. Nobody may watch you vote or force you to tell.",
  ],
  [
    "E",
    "After an election, who is invited to form the government?",
    [
      "The leader of the party with the most seats in the House of Commons",
      "The leader with the most votes in Ontario",
      "The oldest Member of Parliament",
      "The Speaker of the Senate",
    ],
    "The Governor General invites that leader, who becomes Prime Minister.",
  ],
  [
    "E",
    "What is a minority government?",
    [
      "The party in power holds fewer than half of the seats",
      "The government has only women ministers",
      "A government with one party only",
      "A government that lost the election",
    ],
    "It needs support from other parties to pass laws.",
  ],
  [
    "E",
    "Which party is the Official Opposition?",
    [
      "The opposition party with the most seats",
      "The party that won the fewest votes",
      "Any party the Senate picks",
      "The party of the Governor General",
    ],
    "Its role is to peacefully oppose or try to improve government proposals.",
  ],
  [
    "E",
    "What tells you when and where to vote?",
    ["The voter information card", "Your passport", "Your driver's licence", "A letter from your MP"],
    "Elections Canada mails it to everyone on the voters' list.",
  ],
  [
    "E",
    "How many electoral districts (seats in the House of Commons) are there now?",
    ["343", "308", "105", "124"],
    "The guide from 2012 says 308. The number has been 343 since the 2025 election (ourcommons.ca, read Nov 29, 2026).",
  ],
  [
    "E",
    "What happens if the government loses a confidence vote in the House of Commons?",
    [
      "The Prime Minister asks the Governor General to call an election",
      "The Senate takes over",
      "The Sovereign picks a new party",
      "Nothing changes",
    ],
    "The government must keep the confidence of the House.",
  ],
  [
    "J",
    'What does "presumption of innocence" mean?',
    [
      "Everyone is innocent until proven guilty",
      "The police decide guilt",
      "Only citizens get a trial",
      "A judge must agree with the police",
    ],
    "It is the base of the criminal justice system.",
  ],
  [
    "J",
    "Which is the highest court in Canada?",
    ["The Supreme Court of Canada", "The Federal Court", "The Court of King's Bench", "The Tax Court"],
    "The Federal Court deals with matters that concern the federal government.",
  ],
  [
    "J",
    "Which police force enforces federal laws across Canada?",
    [
      "The Royal Canadian Mounted Police (RCMP)",
      "The Ontario Provincial Police",
      "The Canadian Forces",
      "The Sûreté du Québec",
    ],
    "Ontario and Quebec also have their own provincial police.",
  ],
  [
    "J",
    "Which province uses civil law, based on a Civil Code?",
    ["Quebec", "Ontario", "New Brunswick", "Manitoba"],
    "The other provinces use common law.",
  ],
  [
    "S",
    'What does Canada\'s motto "A Mari Usque Ad Mare" mean?',
    ["From sea to sea", "Strong and free", "True north", "Peace and order"],
    "It is on the coat of arms.",
  ],
  [
    "S",
    "What is the national anthem of Canada?",
    ["O Canada", "God Save the King", "The Maple Leaf Forever", "This Land"],
    'It was proclaimed in 1980. The Royal Anthem is "God Save the King".',
  ],
  [
    "S",
    "What are Canada's national winter sport and official summer sport?",
    ["Hockey and lacrosse", "Curling and soccer", "Skiing and baseball", "Hockey and football"],
    "Lacrosse was first played by Aboriginal peoples.",
  ],
  [
    "S",
    "Which is the highest honour available to Canadians, awarded for the most conspicuous bravery?",
    ["The Victoria Cross", "The Order of Canada", "The Stanley Cup", "The Medal of Bravery"],
    "It is given for the most conspicuous bravery in the face of the enemy.",
  ],
  [
    "S",
    "Which animal is a symbol of Canada and appears on the five-cent coin?",
    ["The beaver", "The moose", "The loon", "The polar bear"],
    "The Hudson's Bay Company adopted the beaver centuries ago.",
  ],
  [
    "S",
    "What is the tower at the centre of the Parliament buildings called?",
    ["The Peace Tower", "The Victory Tower", "The Clock Tower", "The Maple Tower"],
    "It was completed in 1927 in memory of the First World War.",
  ],
  [
    "S",
    "When is Victoria Day?",
    ["The Monday before May 25", "July 1", "The first Monday in September", "November 11"],
    "It marks the Sovereign's birthday.",
  ],
  [
    "S",
    "When is Thanksgiving Day in Canada?",
    ["The second Monday in October", "The fourth Thursday in November", "The first Monday in September", "December 26"],
    "Labour Day is the first Monday in September.",
  ],
  [
    "C",
    "Which country is Canada's largest trading partner?",
    ["The United States", "China", "The United Kingdom", "Mexico"],
    "The two countries share the world's longest undefended border.",
  ],
  [
    "C",
    "What are the three main types of industry in Canada?",
    [
      "Service, manufacturing and natural resources",
      "Farming, fishing and mining",
      "Oil, cars and banking",
      "Tourism, technology and trade",
    ],
    "More than 75% of working Canadians have jobs in service industries.",
  ],
  [
    "P",
    "What is the capital of Canada?",
    ["Ottawa", "Toronto", "Montreal", "Kingston"],
    "Queen Victoria chose Ottawa in 1857.",
  ],
  [
    "P",
    "How many provinces and territories does Canada have?",
    [
      "10 provinces and 3 territories",
      "9 provinces and 4 territories",
      "12 provinces and 1 territory",
      "10 provinces and 2 territories",
    ],
    "The territories are Yukon, the Northwest Territories and Nunavut.",
  ],
  [
    "P",
    "Which three oceans border Canada?",
    [
      "Pacific, Atlantic and Arctic",
      "Pacific, Atlantic and Indian",
      "Atlantic, Arctic and Southern",
      "Pacific, Arctic and Indian",
    ],
    "Pacific in the west, Atlantic in the east, Arctic in the north.",
  ],
  [
    "P",
    "What are the five regions of Canada?",
    [
      "Atlantic, Central Canada, Prairie Provinces, West Coast and Northern Territories",
      "East, West, North, South and Centre",
      "Maritimes, Quebec, Ontario, Prairies and Rockies",
      "Coast, Plains, Shield, Arctic and Lakes",
    ],
    "Ontario and Quebec are Central Canada.",
  ],
  [
    "P",
    "What is the capital of Ontario?",
    ["Toronto", "Ottawa", "Hamilton", "Kingston"],
    "Toronto is also Canada's largest city.",
  ],
  [
    "P",
    "Which province has the most people?",
    ["Ontario", "Quebec", "British Columbia", "Alberta"],
    "More than one third of Canadians live in Ontario.",
  ],
  [
    "P",
    "What is the capital of British Columbia?",
    ["Victoria", "Vancouver", "Kelowna", "Whitehorse"],
    "Vancouver is the largest city, but Victoria is the capital.",
  ],
  [
    "P",
    "What is the capital of Alberta?",
    ["Edmonton", "Calgary", "Regina", "Banff"],
    "Alberta is the largest producer of oil and gas.",
  ],
  [
    "C",
    "About how many working Canadians work in service industries?",
    ["More than 75 percent", "About 25 percent", "About half", "Fewer than 10 percent"],
    "Service industries include transport, education, health care, construction, banking and retail.",
  ],
  [
    "C",
    "Which of these is a natural resource industry in Canada?",
    ["Forestry", "Banking", "Retail sales", "Health care"],
    "Natural resource industries are forestry, fishing, agriculture, mining and energy. The other three are service industries.",
  ],
  [
    "P",
    "What is the capital of the province of Quebec?",
    ["Quebec City", "Montreal", "Gatineau", "Trois-Rivières"],
    "Montreal is the second-largest mainly French-speaking city in the world.",
  ],
  [
    "P",
    "What is the capital of Nova Scotia?",
    ["Halifax", "Sydney", "Fredericton", "Charlottetown"],
    "Nova Scotia has the world's highest tides, in the Bay of Fundy.",
  ],
  [
    "C",
    "Which of these does Canada's manufacturing industry make?",
    ["Aircraft and cars", "Fish and timber", "Wheat and canola", "Crude oil and natural gas"],
    "Manufacturing makes paper, high-technology equipment, aerospace technology, cars, machinery, food and clothing. The others come from natural resource industries.",
  ],
  [
    "P",
    "Which is the smallest province, known as the birthplace of Confederation?",
    ["Prince Edward Island", "Nova Scotia", "New Brunswick", "Newfoundland and Labrador"],
    "Its capital is Charlottetown.",
  ],
  [
    "P",
    "What is the capital of Newfoundland and Labrador?",
    ["St. John's", "Saint John", "Gander", "Corner Brook"],
    "It is the most easterly point in North America and has its own time zone.",
  ],
  [
    "P",
    "What are the capitals of Yukon, the Northwest Territories and Nunavut?",
    [
      "Whitehorse, Yellowknife and Iqaluit",
      "Dawson, Inuvik and Nuuk",
      "Yellowknife, Whitehorse and Churchill",
      "Iqaluit, Dawson and Hay River",
    ],
    'The North is called the "Land of the Midnight Sun".',
  ],
  [
    "P",
    "What is the highest mountain in Canada?",
    [
      "Mount Logan, in Yukon",
      "Mount Robson, in British Columbia",
      "Mount Columbia, in Alberta",
      "Mont Tremblant, in Quebec",
    ],
    "It is named after Sir William Logan, a geologist.",
  ],
  [
    "N",
    "Who is Canada's Sovereign?",
    ["King Charles III", "Queen Elizabeth II", "King William V", "King George VI"],
    "The 2012 guide still shows Queen Elizabeth II. Answer with today's fact (gg.ca, read Nov 29, 2026).",
  ],
  [
    "N",
    "Who is the Governor General of Canada?",
    ["Louise Arbour", "Mary Simon", "Julie Payette", "David Johnston"],
    "Louise Arbour is the 31st Governor General, sworn in June 8, 2026 (gg.ca, read Nov 29, 2026).",
  ],
  [
    "N",
    "Who is the Prime Minister of Canada?",
    ["Mark Carney", "Justin Trudeau", "Pierre Poilievre", "Doug Ford"],
    "Read on pm.gc.ca on Nov 29, 2026.",
  ],
  [
    "N",
    "Which party forms the federal government?",
    ["The Liberal Party", "The Conservative Party", "The New Democratic Party", "The Bloc Québécois"],
    "The Liberals hold the most seats in the House of Commons (ourcommons.ca, read Nov 29, 2026).",
  ],
  [
    "N",
    "Which party is the Official Opposition in Ottawa?",
    ["The Conservative Party", "The Liberal Party", "The New Democratic Party", "The Green Party"],
    "It holds the second-most seats. Its leader is Pierre Poilievre (ourcommons.ca, read Nov 29, 2026).",
  ],
  [
    "N",
    "Who is the Lieutenant Governor of Ontario?",
    ["Edith Dumont", "Elizabeth Dowdeswell", "David Onley", "James Bartleman"],
    "Read on lgontario.ca on Nov 29, 2026.",
  ],
  [
    "N",
    "Who is the Premier of Ontario?",
    ["Doug Ford", "Marit Stiles", "Kathleen Wynne", "Olivia Chow"],
    "He leads the Progressive Conservative Party of Ontario (ontario.ca, read Nov 29, 2026).",
  ],
  [
    "N",
    "Which party is the Official Opposition in Ontario?",
    ["The New Democratic Party", "The Liberal Party", "The Progressive Conservative Party", "The Green Party"],
    "Its leader is Marit Stiles (ontariondp.ca, read Nov 29, 2026).",
  ],
  [
    "N",
    "Who is the Mayor of Toronto?",
    ["Olivia Chow", "John Tory", "Doug Ford", "Rob Ford"],
    "Read on toronto.ca on Nov 29, 2026.",
  ],
];
