# Independent normal cell means with a common residual variance.
# One measurement per independent animal, cage mean or litter mean.
size_family <- function(mu, K, method, block, half, goal, sd, alpha, target, fixed, dq) {
  k <- length(mu)
  m <- nrow(K)
  effect <- drop(K %*% mu)
  sizes <- function(n) c(if (half) ceiling(n/2) else n,rep(n,k-1))
  simulate <- method=="Holm" || goal!="each"
  B <- 100000L
  if (simulate) {
    old <- get0(".Random.seed",.GlobalEnv,inherits=FALSE)
    kind <- RNGkind()
    on.exit({
      do.call(RNGkind,as.list(kind))
      if (is.null(old)) rm(".Random.seed",envir=.GlobalEnv) else assign(".Random.seed",old,.GlobalEnv)
    })
    set.seed(1831,kind="L'Ecuyer-CMRG",normal.kind="Inversion",sample.kind="Rejection")
    errors <- matrix(rnorm(B*k),B,k)
    uniforms <- runif(B)
  }
  cache <- new.env(parent=emptyenv())
  cuts <- new.env(parent=emptyenv())
  evaluate <- function(n,scale=1) {
    key <- as.character(n)
    if (scale==1 && !is.null(cache[[key]])) return(cache[[key]])
    counts <- sizes(n)
    df <- sum(counts)-k-if(block) n-1 else 0
    se <- sqrt(drop(K^2 %*% (1/counts)))
    if(is.null(cuts[[key]])) cuts[[key]] <- switch(method,
      Dunnett=dq(rep(sqrt(n/(counts[1]+n)),m),df,level=1-alpha),
      Tukey=qtukey(1-alpha,k,df)/sqrt(2),
      Holm=qt(1-alpha/(2*(m:1)),df),
      qt(1-alpha/2,df))
    critical <- cuts[[key]]
    shift <- effect*scale/(sd*se)
    if (!simulate) {
      p <- rep(1,m)
      ok <- abs(shift)<50
      p[ok] <- pt(-critical,df,shift[ok])+pt(critical,df,shift[ok],lower.tail=FALSE)
      value <- min(p)
    } else {
      # The same joint law as the fitted contrasts and independent residual
      # sum of squares. Use the same draws when changing the candidate n.
      t <- abs(sweep(sweep(errors %*% (t(K)/sqrt(counts)),2,se,"/"),2,shift,"+")) /
        sqrt(qchisq(uniforms,df)/df)
      if (method=="Holm") {
        # Step down. Only still eligible rows may reject the next hypothesis.
        hit <- matrix(FALSE,B,m)
        eligible <- rep(TRUE,B)
        for (cut in critical) {
          at <- cbind(seq_len(B),max.col(t,ties.method="first"))
          eligible <- eligible & t[at]>=cut
          hit[at] <- eligible
          t[at] <- -1
        }
      } else hit <- t>=critical
      p <- colMeans(hit)
      value <- switch(goal,each=min(p),all=mean(rowSums(hit)==m),any=mean(rowSums(hit)>0))
    }
    result <- list(p=p,value=value,counts=counts,df=df)
    if (scale==1) cache[[key]] <- result
    result
  }
  lo <- if(half) 3 else 1
  hi <- lo+1
  while (evaluate(hi)$value<target) {
    if (hi>=2000) stop("More than 2,000 units per group. Check the means and SD.")
    lo <- hi
    hi <- min(2*hi,2000)
  }
  while (hi-lo>1) {
    mid <- floor((lo+hi)/2)
    if (evaluate(mid)$value>=target) hi <- mid else lo <- mid
  }
  z <- evaluate(hi)
  # Reverse question: rescale the prespecified pattern of differences,
  # leaving the design, available numbers and common SD unchanged.
  left <- 0
  right <- 1
  while(evaluate(fixed,right)$value<target) right <- right*2
  for(i in 1:15) {
    mid <- (left+right)/2
    if(evaluate(fixed,mid)$value>=target) right <- mid else left <- mid
  }
  grid <- unique(sort(c(round(seq(if(half)4 else 2,max(hi,fixed),length.out=12)),hi,fixed)))
  list(n=hi,multiplier=right,power=z$value,individual=z$p,counts=z$counts,df=z$df,
       previous=if(lo>=if(half)4 else 2) evaluate(lo)$value else NULL,
       fixed_power=evaluate(fixed)$value, fixed_each=evaluate(fixed)$p,
       curve=lapply(grid,function(i) list(n=i,p=evaluate(i)$value)),
       draws=if(simulate) B else 0)
}

size_groups <- function(a) {
  opt <- function(x,default) if(is.null(x)||identical(x,"")) default else x
  one <- function(x,label) {
    v <- size_number(x,label,100001)
    if (v!=floor(v)) stop(paste("Use a whole number for",label))
    v
  }
  split <- function(x) trimws(strsplit(paste0(x,",."),",",fixed=TRUE)[[1]]) |> head(-1)
  factorial <- a$design=="factor"
  cluster <- a$unit %in% c("cage","litter")
  units <- if(cluster) paste0(a$unit,"s") else "animals"
  size <- if(cluster) one(a$cluster,"animals per independent unit") else 1
  if(cluster && size<2) stop("Give the number of animals sharing each cage or litter.")
  sex <- opt(a$sex,"pooled")
  batch <- opt(a$batch,"schedule")
  sham <- opt(a$sham,"equal")
  goal <- opt(a$goal,"each")
  block <- batch=="block"
  half <- sham=="half"
  if(!batch %in% c("schedule","block")) stop("Give each group several surgery days. Group and day must not coincide.")
  if(factorial && identical(a$row_kind,"sex_rows") && sex=="balance") stop("Sex is already a row factor.")
  if(!sex %in% c("pooled","balance") || !goal %in% c("each","all","any")) stop("Choose how to compare the groups.")
  if(!sham %in% c("equal","half","extra")) stop("Choose how to count the sham group.")
  if(!nzchar(trimws(a$source)) || !nzchar(trimws(a$outcome))) stop("Name the outcome and source of the SD.")
  mu <- suppressWarnings(as.numeric(split(a$means)))
  k <- length(mu)
  type <- a$comparison
  if(k<2 || k>6 || any(!is.finite(mu))) stop("Give two to six expected means, in group order.")
  if(factorial) {
    if(k!=4 || !type %in% c("interaction","rows") || sham!="equal") stop("Use four cells, including both sham cells.")
    rows <- split(a$rows)
    cols <- split(a$cols)
    if(length(rows)!=2 || length(cols)!=2 || any(!nzchar(c(rows,cols))) || anyDuplicated(rows) || anyDuplicated(cols))
      stop("Name two rows and two columns.")
    groups <- as.vector(outer(cols,rows,paste))
    K <- rbind(c(-1,1,0,0),c(0,0,-1,1))
    labels <- paste(cols[2],"-",cols[1],"in",rows)
    method <- "Holm"
    if(type=="interaction") {
      K <- matrix(K[2,]-K[1,],1)
      labels <- paste("Change in",rows[2],"minus change in",rows[1])
      method <- "interaction F"
    }
  } else {
    groups <- split(a$names)
    if(length(groups)!=k || any(!nzchar(groups)) || anyDuplicated(groups)) stop("Give each group a distinct name and one mean.")
    if(!type %in% c("control","every","chosen")) stop("Choose comparisons.")
    method <- switch(type,control="Dunnett",every="Tukey",chosen="Holm")
    pairs <- switch(type,control=cbind(1,2:k),every=t(combn(k,2)),chosen={
      keys <- split(a$pairs)
      if(length(keys)>6 || any(!grepl("^[1-6]-[1-6]$",keys))) stop("Give up to six group pairs, like 1-2, 2-3.")
      p <- t(vapply(strsplit(keys,"-",fixed=TRUE),function(x) sort(as.integer(x)),integer(2)))
      if(any(p>k) || any(p[,1]==p[,2]) || anyDuplicated(p,MARGIN=1)) stop("Check the pairs for missing groups or repeats.")
      p
    })
    K <- diag(k)[pairs[,2],,drop=FALSE]-diag(k)[pairs[,1],,drop=FALSE]
    labels <- paste(groups[pairs[,2]],"-",groups[pairs[,1]])
  }
  if(k==2) {
    if(block || half) stop("Two independent groups need equal allocation. For matched days use paired differences.")
    method <- "Welch"
  }
  if(anyDuplicated(groups)) stop("Use distinct cell names.")
  if(half && (block || type!="control")) stop("Half allocation needs an independent common control.")
  if(block && sham!="equal") stop("Each day needs one unit from each group.")
  extra <- if(sham=="extra") one(a$extra,"additional sham units") else 0
  if(extra && !nzchar(trimws(opt(a$reason,"")))) stop("Explain the separate sham count.")
  capacity <- if(nzchar(opt(a$capacity,""))) one(a$capacity,"daily capacity") else NULL
  if(block && (is.null(capacity) || capacity<k*size)) stop("One complete block per day needs room for every group.")
  if(length(capacity) && capacity<size) stop("A whole cage or litter must fit in a day.")
  alpha <- size_number(a$alpha,"alpha",50)/100
  target <- size_number(a$power,"power",100)/100
  if(alpha<.0001 || target<=.5 || target>.999) stop("Use alpha of at least 0.01% and power above 50% through 99.9%.")
  loss <- vapply(split(a$loss),size_number,0,name="loss",limit=100,zero=TRUE,USE.NAMES=FALSE)/100
  if(length(loss)!=1 && (block || length(loss)!=k))
    stop("Give one loss percentage or one per group. Blocks need a single complete-block loss rate.")
  fixed <- one(a$fixed,"available units")
  if(fixed<(if(half)4 else 2) || fixed>2000) stop("Use at least two per group (four for half controls), up to 2,000.")
  s <- size_number(a$sd,"common SD")
  effect <- drop(K %*% mu)
  if(any(!is.finite(effect) | abs(effect)/s<1e-6 | abs(effect)/s>100)) stop("Each planned comparison needs a meaningful nonzero difference.")
  args <- list(mu=mu,K=K,method=method,block=block,half=half,goal=goal,sd=s,alpha=alpha,target=target,fixed=fixed)
  if(k==2) {
    z <- sandhill_size_core(abs(effect),s,FALSE,alpha,target,fixed)
    z$counts <- rep(z$n,2)
    z$individual <- z$power
    z$fixed_each <- z$fixed_power
    z$multiplier <- z$mde/abs(effect)
    z$draws <- 0
  } else z <- do.call(size_family,c(args,list(dq=sandhill_stats$dunnett_q)))
  prepare <- size_prepare(z$counts,loss)
  z$total <- (sum(prepare)+extra)*size
  if (!is.finite(z$total) || z$total>2e9) stop("Check the loss and unit size.")
  z$prepare <- prepare
  z$family <- TRUE
  z$neighbor <- if(!is.null(z$previous)) sprintf("At %d per full group: %.2f%%.",z$n-1,100*z$previous) else ""
  z$test <- paste(if(block)"Complete day blocks" else "Independent units",method,sep=" · ")
  z$allocation <- paste(sprintf("%s: %d → %d",groups,z$counts,prepare),collapse="   ")
  z$comparisons <- paste(sprintf("%s (Δ %g): %.2f%% / %.2f%%",labels,effect,z$individual*100,z$fixed_each*100),collapse="   ")
  z$criterion <- if(nrow(K)==1) "Planned contrast" else switch(goal,each="Weakest comparison",all="All together",any="At least one")
  z$enough <- prod(pbinom(z$counts-1,prepare,1-loss,lower.tail=FALSE)[if(block) 1 else seq_len(k)])
  z$units <- units
  z$extra <- if(extra) sprintf("Plus %d descriptive sham %s (%s), excluded from testing.",extra,units,a$reason) else ""
  z$reverse <- sprintf("At %d per full group, scale all planned differences by %.3g for %.1f%% power. Detectable differences in order: %s.",
    fixed,z$multiplier,100*target,paste(signif(effect*z$multiplier,4),collapse=", "))
  z$alternative <- ""
  if(half) {
    comparison <- args
    comparison$half <- FALSE
    balanced <- do.call(size_family,c(comparison,list(dq=sandhill_stats$dunnett_q)))
    z$alternative <- sprintf("Equal allocation would need %d per group, %d animals to prepare. The first group here gets half, rounded up.",
        balanced$n,sum(size_prepare(balanced$counts,loss))*size)
  }
  z$balance <- ""
  if(sex=="balance") {
    counts <- c(prepare,if(extra)extra)
    female <- counts%/%2+(counts%%2==1 & cumsum(counts%%2)%%2==1)
    z$balance <- paste("Pool sexes. Female/male",units,paste(sprintf("%s %d/%d",c(groups,if(extra)"Extra sham"),female,counts-female),collapse=", "))
  }
  z$schedule <- ""
  if(length(capacity)) {
    z$days <- if(block) prepare[1] else ceiling((sum(prepare)+extra)/floor(capacity/size))
    z$schedule <- sprintf("%d surgery days at up to %d animals/day. %s",z$days,capacity,
      if(block)"One complete set each day." else if(capacity<k*size)"Rotate incomplete sets across days. Do not confound group with day." else "Spread groups across days. Randomise order within each day.")
  }
  z$uncertainty <- ""
  if(z$draws>0) {
    # Wilson intervals for each reported marginal or joint probability.
    p <- if(goal=="each") z$individual else z$power
    B <- z$draws
    h <- qnorm(.975)
    mid <- (p+h^2/(2*B))/(1+h^2/B)
    w <- h*sqrt(p*(1-p)/B+h^2/(4*B^2))/(1+h^2/B)
    z$uncertainty <- paste("100,000 simulations, seed 1831. Successes and 95% intervals in order:",
      paste(sprintf("%d (%.2f–%.2f%%)",round(p*B),100*(mid-w),100*(mid+w)),collapse=", "),
      if(any(mid-w<=target & mid+w>=target) || (!is.null(z$previous) && abs(z$previous-target)<.0032))
        "Borderline. Adjacent counts may be indistinguishable." else "")
  }
  z$methods <- paste(sprintf("For %s we planned %s (%s, two-sided contrasts, family alpha %g).",
      a$outcome,if(factorial)"two-factor ANOVA" else if(k==2)"a Welch t-test" else "one-way ANOVA",z$test,alpha),
    sprintf("Assumed means %s and common residual SD %g (%s) under normal sampling.",paste(mu,collapse=", "),s,a$source),
    sprintf("%s: %.2f%% power (target %.1f%%). Evaluable to prepared %s at %s%% %s loss: %s.",
      z$criterion,100*z$power,100*target,units,paste(loss*100,collapse=", "),if(block)"complete block" else "unit",z$allocation),
    sprintf("Contrasts and power at planned / available counts: %s.",z$comparisons),
    z$extra,sprintf("%d animals per unit, %d animals total.",size,z$total),z$balance,z$schedule,z$uncertainty,
    "Power assumes evaluable counts. ARRIVE 2.0 item 2, NC3Rs EDA.")
  # Include only the three small dependencies of the exact Dunnett quantile.
  deps <- if(method=="Dunnett") {
    env <- environment(sandhill_stats$dunnett_q)
    paste(vapply(c("hermite","dunnett_inside","dunnett_q"),function(name)
      paste(name,"<-",paste(deparse(get(name,env)),collapse="\n")),""),collapse="\n")
  } else "dunnett_q <- NULL"
  dump <- function(x) paste(capture.output(dput(x)),collapse="\n")
  if(k==2) deps <- paste("dunnett_q <- NULL\nsandhill_size_core <-",paste(deparse(sandhill_size_core),collapse="\n"))
  compute <- if(k==2) function(mu,sd,alpha,target,fixed,...) {
    z <- sandhill_size_core(abs(diff(mu)),sd,FALSE,alpha,target,fixed)
    z$counts <- rep(z$n,2)
    z
  } else size_family
  z$code <- paste0("local({\ncache <- list()\n",deps,"\nf <- ",paste(deparse(compute),collapse="\n"),
    "\nz <- do.call(f,c(",dump(args),",list(dq=dunnett_q)))\nz$prepare <- ceiling(signif(z$counts/(1-",dump(loss),
    "),14))\nz$total <- (sum(z$prepare)+",extra,")*",size,"\nz\n})")
  list(sentence=sprintf("%d animals to prepare. %s.",z$total,method),facts=z)
}
